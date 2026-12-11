//! Where things are: the workspace, its target folder, the app crates and
//! the hosts that ship inside `morpho-android` and `morpho-ios`, read once
//! from `cargo metadata`. The same code builds an app inside the Morpho
//! repository (`cargo xtask`) and an app made with `morpho new` that takes
//! Morpho from crates.io (`morpho`).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::bail;
use crate::util::{bare_cargo, Result};

/// The workspace as `cargo metadata` sees it.
pub struct Layout {
    /// The workspace root (the project folder for a single app).
    pub root: PathBuf,
    /// Cargo's target folder.
    pub target: PathBuf,
    /// The package in the folder the command ran from, if there is one.
    pub current: Option<String>,
    packages: Vec<(String, PathBuf)>,
    /// Each package's `[package.metadata.morpho]`.
    metadata: Vec<(String, serde_json::Value)>,
    /// The folders of path packages: workspace members and path
    /// dependencies, not crates from a registry or git.
    local: Vec<PathBuf>,
}

static LAYOUT: OnceLock<Layout> = OnceLock::new();
static DEFAULT_APP: OnceLock<String> = OnceLock::new();

/// The layout, read from `cargo metadata` the first time it is needed.
pub fn get() -> &'static Layout {
    LAYOUT.get_or_init(|| match Layout::read() {
        Ok(layout) => layout,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    })
}

/// Sets the app `--app` defaults to (`cargo xtask`: the counter sample).
pub fn set_default_app(name: &str) {
    let _ = DEFAULT_APP.set(name.to_string());
}

/// The app to build when `--app` is not given: the one set by the command,
/// else the package in the current folder, else the counter sample.
pub fn default_app() -> String {
    if let Some(name) = DEFAULT_APP.get() {
        return name.clone();
    }
    "counter".to_string()
}

impl Layout {
    fn read() -> Result<Layout> {
        let out = bare_cargo()
            .args(["metadata", "--format-version", "1"])
            .stderr(std::process::Stdio::inherit())
            .output()
            .map_err(|e| format!("could not run `cargo metadata`: {e}"))?;
        if !out.status.success() {
            bail!("`cargo metadata` failed: is this a Rust project (a folder with Cargo.toml)?");
        }
        let json: serde_json::Value = serde_json::from_slice(&out.stdout)?;
        Layout::from_metadata(&json)
    }

    fn from_metadata(json: &serde_json::Value) -> Result<Layout> {
        let path = |key: &str| -> Result<PathBuf> {
            match json[key].as_str() {
                Some(p) => Ok(PathBuf::from(p)),
                None => Err(format!("`cargo metadata` gave no {key}").into()),
            }
        };
        let packages: Vec<(String, PathBuf)> = json["packages"]
            .as_array()
            .map(|all| {
                all.iter()
                    .filter_map(|p| {
                        let name = p["name"].as_str()?.to_string();
                        let dir = Path::new(p["manifest_path"].as_str()?)
                            .parent()?
                            .to_path_buf();
                        Some((name, dir))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let metadata = json["packages"]
            .as_array()
            .map(|all| {
                all.iter()
                    .filter_map(|p| {
                        let morpho = p["metadata"].get("morpho")?.clone();
                        Some((p["name"].as_str()?.to_string(), morpho))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let local = json["packages"]
            .as_array()
            .map(|all| {
                all.iter()
                    .filter(|p| p["source"].is_null())
                    .filter_map(|p| {
                        Some(
                            Path::new(p["manifest_path"].as_str()?)
                                .parent()?
                                .to_path_buf(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        // `resolve.root` is the package of the folder cargo ran in; a
        // virtual workspace has none.
        let root_id = json["resolve"]["root"].as_str();
        let current = root_id.and_then(|id| {
            json["packages"]
                .as_array()?
                .iter()
                .find(|p| p["id"].as_str() == Some(id))?["name"]
                .as_str()
                .map(str::to_string)
        });
        Ok(Layout {
            root: path("workspace_root")?,
            target: path("target_directory")?,
            current,
            packages,
            metadata,
            local,
        })
    }

    /// The folder of package `name`: an app, or a Morpho crate (from the
    /// repository, or from cargo's registry for an app using crates.io).
    pub fn package_dir(&self, name: &str) -> Option<&Path> {
        self.packages
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, dir)| dir.as_path())
    }

    /// Package `name`'s `[package.metadata.morpho]` table (null if none).
    pub fn morpho_metadata(&self, name: &str) -> serde_json::Value {
        self.metadata
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, m)| m.clone())
            .unwrap_or_default()
    }

    /// The folders of the path packages: the workspace's members and their
    /// path dependencies (Morpho's crates in the repository, or with
    /// `morpho new --morpho-path`), not crates from a registry.
    pub fn local_package_dirs(&self) -> Vec<&Path> {
        self.local.iter().map(PathBuf::as_path).collect()
    }

    /// The app's folder: its package, or `examples/<app>` in the repository.
    pub fn app_dir(&self, app: &str) -> PathBuf {
        self.package_dir(app)
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.root.join("examples").join(app))
    }

    /// The Android host (Kotlin, resources) inside `morpho-android`.
    pub fn android_host_main(&self) -> PathBuf {
        self.host("morpho-android", "crates/morpho-android")
            .join("android/src/main")
    }

    /// The iOS host (Swift, header, Info.plist, assets) inside `morpho-ios`.
    pub fn ios_host(&self) -> PathBuf {
        self.host("morpho-ios", "crates/morpho-ios").join("ios")
    }

    fn host(&self, package: &str, in_repo: &str) -> PathBuf {
        self.package_dir(package)
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.root.join(in_repo))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_gives_the_folders_and_the_current_package() {
        let json = serde_json::json!({
            "workspace_root": "/work/my_app",
            "target_directory": "/work/my_app/target",
            "resolve": { "root": "my_app 0.1.0 (path+file:///work/my_app)" },
            "packages": [
                { "name": "my_app", "id": "my_app 0.1.0 (path+file:///work/my_app)",
                  "manifest_path": "/work/my_app/Cargo.toml" },
                { "name": "morpho-android", "id": "morpho-android 0.1.0-alpha.2 (registry)",
                  "manifest_path": "/home/me/.cargo/registry/src/x/morpho-android-0.1.0-alpha.2/Cargo.toml" },
            ],
        });
        let layout = Layout::from_metadata(&json).unwrap();
        assert_eq!(layout.current.as_deref(), Some("my_app"));
        assert_eq!(layout.app_dir("my_app"), Path::new("/work/my_app"));
        assert_eq!(
            layout.android_host_main(),
            Path::new(
                "/home/me/.cargo/registry/src/x/morpho-android-0.1.0-alpha.2/android/src/main"
            )
        );
        // Not a dependency (no iOS target here): the repository's copy.
        assert_eq!(
            layout.ios_host(),
            Path::new("/work/my_app/crates/morpho-ios/ios")
        );
        assert_eq!(layout.target, Path::new("/work/my_app/target"));
    }

    #[test]
    fn a_virtual_workspace_has_no_current_package() {
        let json = serde_json::json!({
            "workspace_root": "/repo", "target_directory": "/repo/target",
            "resolve": { "root": null }, "packages": [],
        });
        let layout = Layout::from_metadata(&json).unwrap();
        assert_eq!(layout.current, None);
        assert_eq!(
            layout.app_dir("gallery"),
            Path::new("/repo/examples/gallery")
        );
    }
}
