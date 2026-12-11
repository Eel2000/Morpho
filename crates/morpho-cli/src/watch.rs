//! `--watch`: rebuild and restart the app each time a source file changes
//! (docs/polish.md §14).
//!
//! This is a hot *restart*: the app starts again from its first screen,
//! with its state lost. On Android only the Rust library is pushed when
//! nothing else changed (the `run` hot-swap), so a change shows in a few
//! seconds without reinstalling; iOS reinstalls on the simulator; the
//! desktop preview restarts its window.
//!
//! Files are polled, which works the same on every system and needs no
//! extra crate: the app's folder and every path package (Morpho's own
//! crates inside the repository, or with `morpho new --morpho-path`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use crate::util::Result;

/// How often the files are checked.
const POLL: Duration = Duration::from_millis(300);

/// Files whose change triggers a rebuild.
const EXTENSIONS: &[&str] = &[
    "rs", "toml", "png", "jpg", "jpeg", "webp", "svg", "ttf", "otf", "json", "kt", "swift",
    "plist", "xml", "h",
];

/// Folders never looked into.
const SKIPPED: &[&str] = &["target", "build", "node_modules"];

/// Each watched file and when it last changed.
pub type Snapshot = BTreeMap<PathBuf, SystemTime>;

/// Reads the watched files under `roots`.
pub fn snapshot(roots: &[PathBuf]) -> Snapshot {
    let mut files = Snapshot::new();
    for root in roots {
        walk(root, &mut files);
    }
    files
}

fn walk(dir: &Path, files: &mut Snapshot) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if !name.starts_with('.') && !SKIPPED.contains(&&*name) {
                walk(&path, files);
            }
        } else if watched(&path) {
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            files.insert(path, modified);
        }
    }
}

fn watched(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The files added, changed or removed between two snapshots.
pub fn changes(before: &Snapshot, after: &Snapshot) -> Vec<PathBuf> {
    let mut changed: Vec<PathBuf> = after
        .iter()
        .filter(|(path, time)| before.get(*path) != Some(time))
        .map(|(path, _)| path.clone())
        .collect();
    changed.extend(before.keys().filter(|p| !after.contains_key(*p)).cloned());
    changed
}

/// Waits until a file under `roots` changes, then until the files stay
/// the same for one more poll (an editor saving several files, a
/// formatter rewriting one). Returns the changed files and the new
/// snapshot.
pub fn wait_for_change(roots: &[PathBuf], before: &Snapshot) -> (Vec<PathBuf>, Snapshot) {
    loop {
        thread::sleep(POLL);
        let mut now = snapshot(roots);
        if changes(before, &now).is_empty() {
            continue;
        }
        loop {
            thread::sleep(POLL);
            let settled = snapshot(roots);
            if settled == now {
                break;
            }
            now = settled;
        }
        return (changes(before, &now), now);
    }
}

/// The folders to watch for app `app`: its own, and every path package.
pub fn roots(app: &str) -> Vec<PathBuf> {
    let layout = crate::layout::get();
    let mut roots = vec![layout.app_dir(app)];
    for dir in layout.local_package_dirs() {
        if !roots.iter().any(|r| dir.starts_with(r)) {
            roots.push(dir.to_path_buf());
        }
    }
    roots
}

/// Runs `step` (build, install, launch), then again after each change,
/// until Ctrl-C. A failed step (a compile error) is reported and the
/// next change tries again.
pub fn run(app: &str, mut step: impl FnMut() -> Result) -> Result {
    let roots = roots(app);
    let mut files = snapshot(&roots);
    eprintln!(
        "Watching {} files in {} folders; Ctrl-C stops. Each change restarts the app (its state is lost).",
        files.len(),
        roots.len()
    );
    loop {
        if let Err(e) = step() {
            eprintln!("error: {e}\nWaiting for the next change.");
        }
        let (changed, now) = wait_for_change(&roots, &files);
        files = now;
        eprintln!("\nChanged: {}", describe(&changed));
    }
}

/// A short list of changed files for the log.
pub fn describe(changed: &[PathBuf]) -> String {
    let names: Vec<String> = changed
        .iter()
        .take(3)
        .map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    match changed.len() {
        n if n > 3 => format!("{} and {} more", names.join(", "), n - 3),
        _ => names.join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("morpho-watch-{}-{name}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join("src")).unwrap();
        dir
    }

    #[test]
    fn only_sources_outside_target_and_hidden_folders_are_watched() {
        let dir = scratch("filter");
        fs::write(dir.join("src/lib.rs"), "fn a() {}").unwrap();
        fs::write(dir.join("Cargo.toml"), "").unwrap();
        fs::write(dir.join("notes.txt"), "").unwrap();
        fs::create_dir_all(dir.join("target/debug")).unwrap();
        fs::write(dir.join("target/debug/x.rs"), "").unwrap();
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join(".git/a.toml"), "").unwrap();
        let files = snapshot(std::slice::from_ref(&dir));
        let names: Vec<_> = files
            .keys()
            .map(|p| p.strip_prefix(&dir).unwrap().to_path_buf())
            .collect();
        assert_eq!(
            names,
            vec![PathBuf::from("Cargo.toml"), PathBuf::from("src/lib.rs")]
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn added_changed_and_removed_files_are_changes() {
        let a = PathBuf::from("a.rs");
        let b = PathBuf::from("b.rs");
        let c = PathBuf::from("c.rs");
        let t0 = SystemTime::UNIX_EPOCH;
        let t1 = t0 + Duration::from_secs(1);
        let before = Snapshot::from([(a.clone(), t0), (b.clone(), t0)]);
        let after = Snapshot::from([(a.clone(), t1), (c.clone(), t0)]);
        let mut changed = changes(&before, &after);
        changed.sort();
        assert_eq!(changed, vec![a, b, c]);
        assert!(changes(&after, &after).is_empty());
    }

    #[test]
    fn a_long_list_is_shortened() {
        let files: Vec<PathBuf> = ["a.rs", "b.rs", "c.rs", "d.rs", "e.rs"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(describe(&files), "a.rs, b.rs, c.rs and 2 more");
        assert_eq!(describe(&files[..1]), "a.rs");
    }
}
