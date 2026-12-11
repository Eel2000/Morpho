//! What an app's networking needs in the APK (docs/app-basics.md §9.2): the
//! INTERNET permission, and for `rustls-platform-verifier` its Kotlin
//! component, `org.rustls.platformverifier`.
//!
//! rustls publishes that component as an `.aar` in a Maven archive on
//! GitHub, versioned like the `rustls-platform-verifier-android` crate. The
//! fast path downloads it once into `~/.morpho`, checks it against the
//! SHA-256 pinned below, dexes its `classes.jar` with the host, and compiles
//! its `res` folder: a network security config that lets the verifier fetch
//! revocation lists (CRLs) over plain HTTP from the hosts CAs publish them
//! on. The APK's manifest points at it. Without it, a certificate that names
//! no OCSP responder (Let's Encrypt's and Google Trust Services' since 2025)
//! fails as revoked: Android tries OCSP, falls back to the CRL, and accepts
//! the certificate only if that CRL can be read. Gradle builds merge the
//! whole `.aar`, its manifest included.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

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
    /// It shows notifications (`morpho-notifications`): Android 13 and
    /// later need POST_NOTIFICATIONS.
    pub notifications: bool,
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
            notifications: version_of("morpho-notifications").is_some(),
        }
    }

    /// The `<application>` attribute for the manifest: the verifier's network
    /// security config, so it can fetch revocation lists over plain HTTP.
    pub fn application_attributes(&self) -> &'static str {
        if self.verifier.is_some() {
            "        android:networkSecurityConfig=\"@xml/network_security_config\"\n"
        } else {
            ""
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

/// The network security config, below the component's `res` folder.
const NETWORK_CONFIG: &str = "xml/network_security_config.xml";

/// The files of the component the fast path uses.
pub struct Component {
    /// Its Kotlin classes, dexed with the host.
    pub jar: PathBuf,
    /// Its resources: the network security config.
    pub res: PathBuf,
}

/// The component for `version`, downloaded and checked once. A copy from
/// before the `res` folder was kept is downloaded again.
pub fn component(version: &str) -> Result<Component> {
    let dir = home()
        .join(".morpho")
        .join(format!("rustls-platform-verifier-{version}"));
    let component = Component {
        jar: dir.join("classes.jar"),
        res: dir.join("res"),
    };
    if component.jar.is_file() && component.res.join(NETWORK_CONFIG).is_file() {
        return Ok(component);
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
    unpack(&bytes, &dir).map_err(|e| format!("{url}: {e}"))?;
    fs::remove_file(&aar).ok();
    Ok(component)
}

/// Writes the `.aar`'s `classes.jar` and `res` folder into `dir`, replacing
/// what was there. The rest (its manifest, R.txt, ProGuard rules) is not
/// needed: the manifest's one attribute comes from
/// [`Network::application_attributes`].
fn unpack(aar: &[u8], dir: &Path) -> Result {
    let mut archive =
        zip::ZipArchive::new(io::Cursor::new(aar)).map_err(|e| format!("not a valid .aar: {e}"))?;
    let res = dir.join("res");
    if res.exists() {
        fs::remove_dir_all(&res)?;
    }
    let mut classes = None;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        // `enclosed_name` refuses absolute paths and `..`.
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        if name == Path::new("classes.jar") {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            classes = Some(bytes);
        } else if name.starts_with("res") {
            let path = dir.join(&name);
            fs::create_dir_all(path.parent().ok_or("a res entry without a folder")?)?;
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            fs::write(path, bytes)?;
        }
    }
    let Some(classes) = classes else {
        bail!("the .aar has no classes.jar");
    };
    if !res.join(NETWORK_CONFIG).is_file() {
        bail!("the .aar has no res/{NETWORK_CONFIG}");
    }
    // Last, so an interrupted unpack is done again: the cache needs both.
    fs::write(dir.join("classes.jar"), classes)?;
    Ok(())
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
                verifier: Some("0.2.0".into()),
                notifications: false,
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
    fn notifications_come_from_their_crate() {
        let tree = "app v0.0.1 (D:\\app)\nmorpho-notifications v0.1.0\n";
        assert!(Network::from_tree(tree).notifications);
    }

    #[test]
    fn the_manifest_points_at_the_network_config_only_with_the_verifier() {
        let with = Network {
            internet: true,
            verifier: Some("0.2.0".into()),
            notifications: false,
        };
        assert!(with
            .application_attributes()
            .contains(r#"android:networkSecurityConfig="@xml/network_security_config""#));
        let without = Network {
            internet: true,
            verifier: None,
            notifications: false,
        };
        assert_eq!(without.application_attributes(), "");
    }

    /// A scratch folder for one test, empty.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("morpho-xtask-{}-{name}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn aar(entries: &[(&str, &str)]) -> Vec<u8> {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, contents) in entries {
            zip.start_file(*name, options).unwrap();
            zip.write_all(contents.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn unpacking_keeps_the_classes_and_the_resources() {
        let dir = scratch("unpack");
        let bytes = aar(&[
            ("AndroidManifest.xml", "<manifest/>"),
            ("classes.jar", "jar"),
            (
                "res/xml/network_security_config.xml",
                "<network-security-config/>",
            ),
            ("R.txt", "int xml network_security_config 0x0"),
            ("../outside.txt", "no"),
        ]);
        unpack(&bytes, &dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("classes.jar")).unwrap(), "jar");
        assert_eq!(
            fs::read_to_string(dir.join("res").join(NETWORK_CONFIG)).unwrap(),
            "<network-security-config/>"
        );
        assert!(!dir.join("AndroidManifest.xml").exists());
        assert!(!dir.join("R.txt").exists());
        assert!(!dir.parent().unwrap().join("outside.txt").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_aar_without_the_network_config_is_refused() {
        let dir = scratch("no-config");
        let bytes = aar(&[("classes.jar", "jar")]);
        let error = unpack(&bytes, &dir).unwrap_err().to_string();
        assert!(error.contains("network_security_config"), "{error}");
        // Nothing the cache would take for a finished download.
        assert!(!dir.join("classes.jar").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_pinned_hash_is_a_sha256() {
        for (_, hash) in KNOWN {
            assert_eq!(hash.len(), 64);
            assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
        }
    }
}
