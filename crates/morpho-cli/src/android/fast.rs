//! The fast debug build: an APK made without Gradle.
//!
//! cargo-ndk builds the Rust library; the Kotlin host is compiled once by kotlinc
//! and d8 and cached under `~/.morpho/host/<key>` (the key hashes the host
//! sources and tool versions, so it rebuilds only when the framework's host
//! changes); aapt2 links the manifest; the DEX and libraries are added to the
//! archive; zipalign and apksigner finish it.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::{java_tool, kotlin, with_jdk, App, Sdk, COMPILE_SDK, MIN_SDK};
use crate::util::{cargo, cmd, exec, home, Result};

const MANIFEST_TEMPLATE: &str = include_str!("../../templates/AndroidManifest.xml");

/// `target/android/<app>/lib`, filled by cargo-ndk as `<abi>/lib<name>.so`.
fn libs_dir(app: &App) -> PathBuf {
    app.out_dir().join("lib")
}

pub fn lib_path(app: &App, abi: &str) -> PathBuf {
    libs_dir(app)
        .join(abi)
        .join(format!("lib{}.so", app.lib_name))
}

/// Builds `lib<app>.so` for each ABI: optimised (the CPU renderer is too slow
/// to judge the app by otherwise), or with `debug` unoptimised with full debug
/// info, for LLDB.
pub fn build_libs(sdk: &Sdk, app: &App, abis: &[String], debug: bool) -> Result {
    let libs = libs_dir(app);
    if libs.exists() {
        fs::remove_dir_all(&libs)?;
    }
    fs::create_dir_all(&libs)?;
    let mut c = cargo();
    c.arg("ndk");
    for abi in abis {
        c.args(["-t", abi]);
    }
    c.args(["--platform", MIN_SDK, "-o"])
        .arg(&libs)
        .args(["build", "-p", &app.name, "--lib"]);
    if !debug {
        c.arg("--release");
    }
    exec(
        c.env("ANDROID_HOME", &sdk.home)
            .env("ANDROID_NDK_HOME", sdk.ndk()?),
    )
}

fn manifest(app: &App) -> String {
    MANIFEST_TEMPLATE
        .replace("@PACKAGE@", &app.package)
        .replace("@LIB_NAME@", &app.lib_name)
        .replace("@LABEL@", &app.label)
        .replace("@PERMISSIONS@", &permissions(app))
        .replace("@NETWORK_CONFIG@", app.network.application_attributes())
}

/// The `<uses-permission>` lines: networking's, then the declared ones.
fn permissions(app: &App) -> String {
    let mut device = app.device.clone();
    if app.network.notifications {
        device.add_android("android.permission.POST_NOTIFICATIONS", None);
    }
    app.network.permissions() + &device.manifest_lines()
}

/// The rustls verifier's `res` folder, if the app checks certificates with
/// it: its network security config.
fn verifier_res(app: &App) -> Result<Option<PathBuf>> {
    match &app.network.verifier {
        Some(version) => Ok(Some(super::verifier::component(version)?.res)),
        None => Ok(None),
    }
}

/// Hashes the files below `dir`, by their paths relative to it and their
/// contents.
fn hash_files(hash: &mut Sha256, dir: &Path) -> Result {
    for file in files_under(dir, None)? {
        hash.update(file.strip_prefix(dir)?.to_string_lossy().as_bytes());
        hash.update([0]);
        hash.update(fs::read(&file)?);
    }
    Ok(())
}

/// The compiled Kotlin host: `classes*.dex` in `dir`.
pub struct HostDex {
    dir: PathBuf,
    key: String,
}

/// What the installed APK depends on besides the Rust library. Equal
/// fingerprints mean pushing the new library is enough.
pub fn fingerprint(app: &App, abis: &[String], host: &HostDex) -> Result<String> {
    let mut hash = Sha256::new()
        .chain_update(manifest(app))
        .chain_update([0])
        .chain_update(&host.key)
        .chain_update([0])
        .chain_update(abis.join(","));
    hash_files(&mut hash, &host_res_dir())?;
    if let Some(res) = verifier_res(app)? {
        hash.update([0]);
        hash_files(&mut hash, &res)?;
    }
    Ok(hex(&hash.finalize()))
}

fn host_main_dir() -> PathBuf {
    crate::layout::get().android_host_main()
}

/// The host's resources (launcher icon, launch screen, theme).
fn host_res_dir() -> PathBuf {
    host_main_dir().join("res")
}

/// The Kotlin sources of the host, in the morpho-android crate.
fn host_sources() -> Result<Vec<PathBuf>> {
    let dir = host_main_dir().join("kotlin");
    let files = files_under(&dir, Some("kt"))?;
    if files.is_empty() {
        crate::bail!("no Kotlin host sources in {}", dir.display());
    }
    Ok(files)
}

/// Files below `dir` (with extension `ext`, if given), sorted.
fn files_under(dir: &Path, ext: Option<&str>) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d)? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if ext.is_none_or(|ext| path.extension().is_some_and(|e| e == ext)) {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Compiles the host to DEX, with the Java libraries `app` needs (the rustls
/// verifier's component), or returns the cached copy.
pub fn host_dex(sdk: &Sdk, app: &App) -> Result<HostDex> {
    let sources = host_sources()?;
    let jars = match &app.network.verifier {
        Some(version) => vec![super::verifier::component(version)?.jar],
        None => Vec::new(),
    };
    let kotlinc = kotlin::find()?;
    let build_tools = sdk.build_tools()?;
    let mut hash = Sha256::new()
        .chain_update(format!("kotlinc {}\0", kotlinc.version))
        .chain_update(format!(
            "build-tools {}\0",
            build_tools
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
        ))
        .chain_update(format!("android-{COMPILE_SDK} min {MIN_SDK}\0"));
    for src in &sources {
        hash.update(
            src.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .as_bytes(),
        );
        hash.update([0]);
        hash.update(fs::read(src)?);
        hash.update([0]);
    }
    for jar in &jars {
        hash.update(b"jar\0");
        hash.update(fs::read(jar)?);
        hash.update([0]);
    }
    let key = hex(&hash.finalize())[..16].to_string();
    let dir = home().join(".morpho").join("host").join(&key);
    if dir.join("classes.dex").is_file() {
        return Ok(HostDex { dir, key });
    }

    eprintln!("Compiling the Kotlin host (cached until it changes)");
    let android_jar = sdk.platform_jar()?;
    let tmp = dir.with_extension("tmp");
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    fs::create_dir_all(&tmp)?;
    let classes = tmp.join("host.jar");
    exec(
        with_jdk(&mut cmd(&kotlinc.bin))?
            .args(&sources)
            .arg("-classpath")
            .arg(&android_jar)
            .args(["-jvm-target", "11", "-nowarn"])
            // Null checks on Java calls bloat the DEX; the host only calls Android.
            .args([
                "-Xno-param-assertions",
                "-Xno-call-assertions",
                "-Xno-receiver-assertions",
            ])
            .arg("-d")
            .arg(&classes),
    )?;
    // No shrinking here: the debug DEX carries the whole Kotlin stdlib (about
    // 1-2 MB). Release builds go through Gradle, where R8 strips it.
    let dex_dir = tmp.join("dex");
    fs::create_dir_all(&dex_dir)?;
    exec(
        with_jdk(&mut cmd(sdk.build_tool("d8")?))?
            .args(["--min-api", MIN_SDK, "--lib"])
            .arg(&android_jar)
            .arg("--output")
            .arg(&dex_dir)
            .arg(&classes)
            .arg(&kotlinc.stdlib)
            .args(&jars),
    )?;
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::rename(&dex_dir, &dir)?;
    fs::remove_dir_all(&tmp).ok();
    Ok(HostDex { dir, key })
}

/// Packages and signs the debug APK. Needs [`build_libs`] first.
pub fn package(sdk: &Sdk, app: &App, abis: &[String], host: &HostDex) -> Result<PathBuf> {
    let out = app.out_dir();
    fs::create_dir_all(&out)?;
    let manifest_path = out.join("AndroidManifest.xml");
    fs::write(&manifest_path, manifest(app))?;

    // The host's icon, launch screen and theme, and the rustls verifier's
    // network security config. Fast to compile; done every time.
    let mut compiled = vec![(host_res_dir(), out.join("res.zip"))];
    if let Some(res) = verifier_res(app)? {
        compiled.push((res, out.join("verifier-res.zip")));
    }
    for (dir, zip) in &compiled {
        exec(
            cmd(sdk.build_tool("aapt2")?)
                .args(["compile", "--dir"])
                .arg(dir)
                .arg("-o")
                .arg(zip),
        )?;
    }

    let resources = out.join("resources.apk");
    exec(
        cmd(sdk.build_tool("aapt2")?)
            .arg("link")
            .args(compiled.iter().map(|(_, zip)| zip))
            .arg("-o")
            .arg(&resources)
            .arg("-I")
            .arg(sdk.platform_jar()?)
            .arg("--manifest")
            .arg(&manifest_path)
            .args(["--min-sdk-version", MIN_SDK])
            .args(["--target-sdk-version", COMPILE_SDK]),
    )?;

    let base = out.join("base.apk");
    write_apk(&resources, &host.dir, &libs_dir(app), abis, &base)?;

    let aligned = out.join("aligned.apk");
    exec(
        cmd(sdk.build_tool("zipalign")?)
            .args(["-p", "-f", "4"])
            .arg(&base)
            .arg(&aligned),
    )?;
    let apk = out.join(format!("{}-debug.apk", app.name));
    exec(
        with_jdk(&mut cmd(sdk.build_tool("apksigner")?))?
            .args(["sign", "--ks"])
            .arg(debug_keystore()?)
            .args(["--ks-pass", "pass:android", "--key-pass", "pass:android"])
            .arg("--out")
            .arg(&apk)
            .arg(&aligned),
    )?;
    Ok(apk)
}

/// Writes `out`: the entries of the aapt2 output, copied unchanged, the host's
/// `classes*.dex`, then `lib/<abi>/*.so` uncompressed so Android can map them in
/// place (zipalign then page-aligns them).
///
/// A fresh archive rather than appending to aapt2's: appending rewrites the
/// central directory, so its headers stop matching aapt2's and zipalign warns.
fn write_apk(resources: &Path, dex_dir: &Path, libs: &Path, abis: &[String], out: &Path) -> Result {
    let mut input = zip::ZipArchive::new(fs::File::open(resources)?)?;
    let mut zip = zip::ZipWriter::new(fs::File::create(out)?);
    for i in 0..input.len() {
        zip.raw_copy_file(input.by_index_raw(i)?)?;
    }
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for dex in sorted_dir(dex_dir)? {
        let name = file_name(&dex);
        if name.starts_with("classes") && name.ends_with(".dex") {
            zip.start_file(name, deflated)?;
            io::copy(&mut fs::File::open(&dex)?, &mut zip)?;
        }
    }
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for abi in abis {
        for lib in sorted_dir(&libs.join(abi))? {
            zip.start_file(format!("lib/{abi}/{}", file_name(&lib)), stored)?;
            io::copy(&mut fs::File::open(&lib)?, &mut zip)?;
        }
    }
    zip.finish()?.flush()?;
    Ok(())
}

fn sorted_dir(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort();
    Ok(paths)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The standard Android debug keystore, created on first use.
fn debug_keystore() -> Result<PathBuf> {
    let dir = home().join(".android");
    let keystore = dir.join("debug.keystore");
    if keystore.is_file() {
        return Ok(keystore);
    }
    fs::create_dir_all(&dir)?;
    exec(
        cmd(java_tool("keytool")?)
            .args(["-genkeypair", "-keystore"])
            .arg(&keystore)
            .args(["-storepass", "android", "-keypass", "android"])
            .args([
                "-alias",
                "androiddebugkey",
                "-keyalg",
                "RSA",
                "-keysize",
                "2048",
            ])
            .args([
                "-validity",
                "10000",
                "-dname",
                "CN=Android Debug,O=Android,C=US",
            ]),
    )?;
    Ok(keystore)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::android::verifier::Network;

    fn app(verifier: Option<&str>) -> App {
        App {
            name: "gallery".into(),
            lib_name: "gallery".into(),
            package: "dev.morpho.gallery".into(),
            label: "Gallery".into(),
            network: Network {
                internet: verifier.is_some(),
                verifier: verifier.map(Into::into),
                notifications: false,
            },
            device: Default::default(),
            gradle: None,
        }
    }

    /// The `<application ...>` start tag of `manifest`.
    fn application_tag(manifest: &str) -> &str {
        let start = manifest.find("<application").unwrap();
        let end = start + manifest[start..].find('>').unwrap();
        &manifest[start..=end]
    }

    #[test]
    fn with_the_verifier_the_application_points_at_its_network_config() {
        let manifest = manifest(&app(Some("0.2.0")));
        let tag = application_tag(&manifest);
        assert!(tag.contains(r#"android:networkSecurityConfig="@xml/network_security_config""#));
        assert!(tag.contains(r#"android:theme="@style/Theme.Morpho""#));
        assert!(manifest.contains("android.permission.INTERNET"));
        assert!(!manifest.contains("@NETWORK_CONFIG@"));
        assert_eq!(manifest.matches("networkSecurityConfig").count(), 1);
    }

    #[test]
    fn without_it_the_manifest_has_no_network_config() {
        let manifest = manifest(&app(None));
        assert!(!manifest.contains("networkSecurityConfig"));
        assert!(!manifest.contains("@NETWORK_CONFIG@"));
        assert!(application_tag(&manifest).contains(r#"android:theme="@style/Theme.Morpho""#));
    }
}
