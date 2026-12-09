//! What an app's networking needs in the APK (docs/app-basics.md §9.2): the
//! INTERNET permission, and for `rustls-platform-verifier` its Kotlin
//! component, `org.rustls.platformverifier`.
//!
//! rustls publishes that component as an `.aar` in a Maven archive on
//! GitHub, versioned like the `rustls-platform-verifier-android` crate. The
//! fast path downloads it once into `~/.morpho`, checks it against the
//! SHA-256 pinned below, and dexes its `classes.jar` with the host. The
//! `.aar` also sets a network security config that lets the verifier fetch
//! revocation lists over plain HTTP; the fast path leaves it out (Android's
//! revocation checks are best effort). Gradle builds merge the whole `.aar`.

use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use super::fast::hex;
use crate::bail;
use crate::util::{capture, cargo, cmd, exec, home, which, Result};

/// The Rust crate whose version names the Kotlin component's.
const CRATE: &str = "rustls-platform-verifier-android";

const MAVEN: &str = "https://github.com/rustls/rustls-platform-verifier/raw/maven-archive/android-release-support/maven/org/rustls/rustls-platform-verifier";

/// SHA-256 of each `.aar` Morpho has checked (its SHA-1 matched the one
/// rustls publishes beside it). A new version of the crate needs its hash
/// added here.
const KNOWN: &[(&str, &str)] = &[(
    "0.2.0",
    "aa021794230fbc2f0be355999e2cf67398dd563de066a2e17001ffbd0b69101b",
)];

/// What an app's Rust dependencies ask of the APK.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Network {
    /// It makes network requests: the APK asks for INTERNET.
    pub internet: bool,
    /// The `rustls-platform-verifier-android` version, if it checks
    /// certificates with the platform verifier.
    pub verifier: Option<String>,
}

impl Network {
    /// Reads the app's Android dependency tree.
    pub fn of(app: &str) -> Result<Network> {
        let tree = capture(cargo().args([
            "tree",
            "-p",
            app,
            "--target",
            "aarch64-linux-android",
            "-e",
            "normal",
            "--prefix",
            "none",
        ]))?;
        Ok(Network::from_tree(&tree))
    }

    fn from_tree(tree: &str) -> Network {
        let version_of = |name: &str| {
            tree.lines().find_map(|line| {
                let rest = line.strip_prefix(name)?.strip_prefix(" v")?;
                Some(rest.split_whitespace().next()?.to_string())
            })
        };
        Network {
            internet: ["morpho-http", "reqwest"]
                .iter()
                .any(|name| version_of(name).is_some()),
            verifier: version_of(CRATE),
        }
    }

    /// The `<uses-permission>` lines for the manifest.
    pub fn permissions(&self) -> String {
        if self.internet {
            "    <uses-permission android:name=\"android.permission.INTERNET\" />\n".into()
        } else {
            String::new()
        }
    }
}

/// The component's `classes.jar` for `version`, downloaded and checked
/// once.
pub fn classes_jar(version: &str) -> Result<PathBuf> {
    let dir = home()
        .join(".morpho")
        .join(format!("rustls-platform-verifier-{version}"));
    let jar = dir.join("classes.jar");
    if jar.is_file() {
        return Ok(jar);
    }
    let Some((_, expected)) = KNOWN.iter().find(|(v, _)| *v == version) else {
        bail!(
            "{CRATE} {version} has no pinned SHA-256 in xtask/src/android/verifier.rs: \
             check its .aar from {MAVEN}/{version}/ against the published .sha1 and add it"
        );
    };
    fs::create_dir_all(&dir)?;
    let url = format!("{MAVEN}/{version}/rustls-platform-verifier-{version}.aar");
    let aar = dir.join("component.aar.part");
    eprintln!("Downloading the rustls platform verifier's Android component {version} once");
    let curl = which("curl").ok_or("curl not found: it downloads the rustls verifier's .aar")?;
    exec(
        cmd(curl)
            .args(["-fL", "--retry", "3", "-o"])
            .arg(&aar)
            .arg(&url),
    )?;
    let bytes = fs::read(&aar)?;
    let got = hex(&Sha256::digest(&bytes));
    if got != *expected {
        fs::remove_file(&aar).ok();
        bail!("{url} has SHA-256 {got}, expected {expected}");
    }
    let mut archive = zip::ZipArchive::new(io::Cursor::new(bytes))
        .map_err(|e| format!("{url} is not a valid .aar: {e}"))?;
    let mut classes = Vec::new();
    archive
        .by_name("classes.jar")
        .map_err(|e| format!("{url} has no classes.jar: {e}"))?
        .read_to_end(&mut classes)?;
    fs::write(&jar, classes)?;
    fs::remove_file(&aar).ok();
    Ok(jar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_tree_needs() {
        let tree = "gallery v0.0.1 (D:\\gallery)\nmorpho-http v0.0.1 (D:\\http)\nreqwest v0.13.5\nrustls-platform-verifier-android v0.2.0\n";
        assert_eq!(
            Network::from_tree(tree),
            Network {
                internet: true,
                verifier: Some("0.2.0".into())
            }
        );
        assert!(Network::from_tree(tree).permissions().contains("INTERNET"));
    }

    #[test]
    fn an_app_without_networking_asks_for_nothing() {
        let tree = "counter v0.0.1 (D:\\counter)\nmorpho-core v0.0.1 (D:\\core)\n";
        assert_eq!(Network::from_tree(tree), Network::default());
        assert_eq!(Network::from_tree(tree).permissions(), "");
    }

    #[test]
    fn every_pinned_hash_is_a_sha256() {
        for (_, hash) in KNOWN {
            assert_eq!(hash.len(), 64);
            assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
        }
    }
}
