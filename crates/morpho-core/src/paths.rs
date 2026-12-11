//! Where an app keeps its files (docs/app-basics.md §8). Android and iOS
//! hosts set the folders at startup, from the system, before the app's
//! root (and the services it provides) is made. Desktop needs no host: it
//! uses the usual per-user folders, named after the executable.

use std::path::PathBuf;
use std::sync::OnceLock;

/// The three folders, as a host sets them.
#[derive(Clone, Debug)]
pub struct Dirs {
    /// Files the app keeps: databases, settings. Backed up.
    pub data: PathBuf,
    /// Files the app can download again. The system may delete them.
    pub cache: PathBuf,
    /// Scratch files, gone after a while.
    pub temp: PathBuf,
}

static DIRS: OnceLock<Dirs> = OnceLock::new();

/// Sets the folders. For hosts, once at startup; later calls are ignored.
#[doc(hidden)]
pub fn set(dirs: Dirs) {
    let _ = DIRS.set(dirs);
}

fn dirs() -> &'static Dirs {
    DIRS.get_or_init(|| {
        if cfg!(any(test, target_os = "android", target_os = "ios")) {
            // Morpho's own tests, or a phone whose host did not set them:
            // folders under the system's temp folder.
            let base = std::env::temp_dir().join("morpho");
            return Dirs {
                data: base.join("data"),
                cache: base.join("cache"),
                temp: base.join("tmp"),
            };
        }
        let name = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "morpho".into());
        desktop(&name)
    })
}

/// Files the app keeps: the system backs them up and never clears them.
/// Android `getFilesDir()`, iOS `Library/Application Support`. Created if
/// missing (it is on a fresh iOS install).
pub fn data_dir() -> PathBuf {
    ensure(&dirs().data)
}

/// Files the app can rebuild: the system may clear them when space is
/// short. Android `getCacheDir()`, iOS `Library/Caches`.
pub fn cache_dir() -> PathBuf {
    ensure(&dirs().cache)
}

/// Files for a moment: the system clears them freely.
pub fn temp_dir() -> PathBuf {
    ensure(&dirs().temp)
}

fn ensure(dir: &PathBuf) -> PathBuf {
    // A failure shows up as the caller's own error when it opens a file.
    let _ = std::fs::create_dir_all(dir);
    dir.clone()
}

/// The desktop folders for an app named `name`, as an app without a
/// host (desktop) gets them: Windows `%APPDATA%` and
/// `%LOCALAPPDATA%`, macOS `~/Library`, Linux the XDG folders.
#[doc(hidden)]
pub fn desktop(name: &str) -> Dirs {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let home = env("HOME")
        .or_else(|| env("USERPROFILE"))
        .unwrap_or_default();
    let (data, cache) = if cfg!(windows) {
        let roaming = env("APPDATA").unwrap_or_else(|| home.join("AppData/Roaming"));
        let local = env("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData/Local"));
        (roaming.join(name), local.join(name).join("cache"))
    } else if cfg!(target_os = "macos") {
        let lib = home.join("Library");
        (
            lib.join("Application Support").join(name),
            lib.join("Caches").join(name),
        )
    } else {
        let data = env("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
        let cache = env("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache"));
        (data.join(name), cache.join(name))
    };
    Dirs {
        data,
        cache,
        temp: std::env::temp_dir().join(name),
    }
}
