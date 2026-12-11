//! Finds kotlinc for the fast path: KOTLINC_HOME, then PATH, then a pinned copy
//! downloaded once into `~/.morpho/kotlinc-<version>` and checked by SHA-256.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::fast::hex;
use crate::bail;
use crate::util::{cmd, exec, home, tool_in, which, Result};

/// Matches the Kotlin that the Gradle path gets from AGP 9.
const VERSION: &str = "2.5.0";
/// From the `.sha256` file published with the GitHub release.
const SHA256: &str = "eed3e0c994d7588d27f74e80c5623a97118006d78ed2c5bb756af97903815a27";

pub struct Kotlinc {
    pub bin: PathBuf,
    /// Dexed into the host: compiled Kotlin calls into it.
    pub stdlib: PathBuf,
    pub version: String,
}

pub fn find() -> Result<Kotlinc> {
    if let Some(home) = std::env::var_os("KOTLINC_HOME") {
        return from_home(Path::new(&home));
    }
    if let Some(bin) = which("kotlinc") {
        // bin/kotlinc may be a symlink (Homebrew, SDKMAN): resolve to the real home.
        let bin = fs::canonicalize(&bin).unwrap_or(bin);
        if let Some(home) = bin.parent().and_then(Path::parent) {
            if let Ok(found) = from_home(home) {
                return Ok(found);
            }
        }
    }
    from_home(&download()?)
}

fn from_home(home: &Path) -> Result<Kotlinc> {
    let bin = tool_in(&home.join("bin"), "kotlinc")
        .ok_or_else(|| format!("no kotlinc in {}", home.join("bin").display()))?;
    let stdlib = home.join("lib").join("kotlin-stdlib.jar");
    if !stdlib.is_file() {
        bail!("{} is missing", stdlib.display());
    }
    let version = fs::read_to_string(home.join("build.txt"))
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    Ok(Kotlinc {
        bin,
        stdlib,
        version,
    })
}

/// The pinned kotlinc, downloaded on first use.
fn download() -> Result<PathBuf> {
    let morpho = home().join(".morpho");
    let dir = morpho.join(format!("kotlinc-{VERSION}"));
    let kotlinc_home = dir.join("kotlinc");
    if kotlinc_home.join("build.txt").is_file() {
        return Ok(kotlinc_home);
    }
    fs::create_dir_all(&morpho)?;
    let url = format!(
        "https://github.com/JetBrains/kotlin/releases/download/v{VERSION}/kotlin-compiler-{VERSION}.zip"
    );
    let zip_path = morpho.join(format!("kotlin-compiler-{VERSION}.zip.part"));
    eprintln!("Downloading kotlinc {VERSION} once into {}", dir.display());
    let curl =
        which("curl").ok_or("curl not found: install kotlinc yourself or set KOTLINC_HOME")?;
    exec(
        cmd(curl)
            .args(["-fL", "--retry", "3", "-o"])
            .arg(&zip_path)
            .arg(&url),
    )?;

    let mut sha = Sha256::new();
    io::copy(&mut fs::File::open(&zip_path)?, &mut sha)?;
    let got = hex(&sha.finalize());
    if got != SHA256 {
        fs::remove_file(&zip_path).ok();
        bail!("kotlinc download from {url} has SHA-256 {got}, expected {SHA256}");
    }

    let tmp = dir.with_extension("tmp");
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    zip::ZipArchive::new(fs::File::open(&zip_path)?)?.extract(&tmp)?;
    #[cfg(unix)]
    for entry in fs::read_dir(tmp.join("kotlinc").join("bin"))? {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(entry?.path(), fs::Permissions::from_mode(0o755))?;
    }
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::rename(&tmp, &dir)?;
    fs::remove_file(&zip_path).ok();
    Ok(kotlinc_home)
}
