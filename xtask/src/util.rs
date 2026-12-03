//! Process and path helpers shared by the Android and iOS tasks.

use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Returns early with a formatted error message.
#[macro_export]
macro_rules! bail {
    ($($arg:tt)*) => {
        return Err(format!($($arg)*).into())
    };
}

/// The workspace root.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives inside the workspace")
        .to_path_buf()
}

/// A command that runs from the workspace root.
pub fn cmd(program: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(program);
    c.current_dir(root());
    c
}

/// The cargo that started this task, so the same toolchain builds the app.
pub fn cargo() -> Command {
    cmd(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

/// Runs a command with its output shown, failing if it fails.
pub fn exec(c: &mut Command) -> Result {
    eprintln!("> {}", show(c));
    let status = c
        .status()
        .map_err(|e| format!("could not start `{}`: {e}", show(c)))?;
    if !status.success() {
        bail!("`{}` failed ({status})", show(c));
    }
    Ok(())
}

/// Runs a command and returns its standard output, failing if it fails.
pub fn capture(c: &mut Command) -> Result<String> {
    let out = c
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("could not start `{}`: {e}", show(c)))?;
    if !out.status.success() {
        bail!("`{}` failed ({})", show(c), out.status);
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn show(c: &Command) -> String {
    let mut s = c.get_program().to_string_lossy().into_owned();
    for arg in c.get_args() {
        s.push(' ');
        s.push_str(&arg.to_string_lossy());
    }
    s
}

/// Finds the executable `name` in `dir`, including Windows `.exe`, `.bat` and `.cmd` files.
pub fn tool_in(dir: &Path, name: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".bat", ".cmd"]
    } else {
        &[""]
    };
    exts.iter()
        .map(|ext| dir.join(format!("{name}{ext}")))
        .find(|p| p.is_file())
}

/// Finds the executable `name` on `PATH`.
pub fn which(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?).find_map(|dir| tool_in(&dir, name))
}

pub fn home() -> PathBuf {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .expect("HOME or USERPROFILE is set")
}

/// The subdirectory of `dir` with the highest version number, such as the newest NDK.
pub fn latest_version_dir(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .max_by_key(|p| version_key(&p.file_name().unwrap_or_default().to_string_lossy()))
}

fn version_key(s: &str) -> Vec<u64> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// Parses `--flag value` pairs, accepting only the flags in `known`.
pub fn parse_flags<'a>(args: &[&'a str], known: &[&str]) -> Result<Vec<(&'a str, &'a str)>> {
    let mut flags = Vec::new();
    let mut it = args.iter();
    while let Some(&flag) = it.next() {
        if !known.contains(&flag) {
            bail!("unknown option `{flag}` (expected {})", known.join(", "));
        }
        let Some(&value) = it.next() else {
            bail!("`{flag}` needs a value");
        };
        flags.push((flag, value));
    }
    Ok(flags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(version_key("27.2.12479018") > version_key("27.0.9"));
        assert!(version_key("36.1.0") > version_key("36.0.0"));
        assert!(version_key("10.0") > version_key("9.9"));
    }

    #[test]
    fn flags_need_values_and_known_names() {
        let ok = parse_flags(&["--abi", "x86_64", "--avd", "Pixel"], &["--abi", "--avd"]).unwrap();
        assert_eq!(ok, [("--abi", "x86_64"), ("--avd", "Pixel")]);
        assert!(parse_flags(&["--abi"], &["--abi"]).is_err());
        assert!(parse_flags(&["--nope", "1"], &["--abi"]).is_err());
    }
}
