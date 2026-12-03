//! `cargo xtask android build|run`: a debug-signed APK without Gradle.
//!
//! The demo uses `NativeActivity`, so the APK holds only the manifest and the Rust
//! library: cargo-ndk builds the library, and the SDK's aapt2, zipalign and apksigner
//! package and sign it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use crate::bail;
use crate::util::{
    capture, cargo, cmd, exec, home, latest_version_dir, parse_flags, root, tool_in, which, Result,
};

const PACKAGE: &str = "dev.morpho.demo";
const ACTIVITY: &str = "android.app.NativeActivity";
const MIN_SDK: &str = "26";
const TARGET_SDK: &str = "34";
const ABIS: [&str; 4] = ["arm64-v8a", "armeabi-v7a", "x86_64", "x86"];

/// Replaced in android/AndroidManifest.xml by the app's library name.
const LIB_NAME_PLACEHOLDER: &str = "@LIB_NAME@";

/// The app built when `--app` is not given.
pub const DEFAULT_APP: &str = "counter";

pub struct Options {
    /// Cargo package of the app; its library is the one the activity loads.
    app: String,
    abis: Vec<String>,
    avd: Option<String>,
    serial: Option<String>,
}

impl Options {
    pub fn parse(args: &[&str]) -> Result<Self> {
        let mut opts = Options {
            app: DEFAULT_APP.to_string(),
            abis: Vec::new(),
            avd: None,
            serial: None,
        };
        for (flag, value) in parse_flags(args, &["--app", "--abi", "--avd", "--serial"])? {
            match flag {
                "--app" => opts.app = value.to_string(),
                "--abi" if ABIS.contains(&value) => opts.abis.push(value.to_string()),
                "--abi" => bail!("unknown ABI `{value}` (expected {})", ABIS.join(", ")),
                "--avd" => opts.avd = Some(value.to_string()),
                _ => opts.serial = Some(value.to_string()),
            }
        }
        Ok(opts)
    }
}

pub fn build(opts: &Options) -> Result {
    let sdk = Sdk::find()?;
    let abis = if opts.abis.is_empty() {
        vec![host_emulator_abi().to_string()]
    } else {
        opts.abis.clone()
    };
    build_apk(&sdk, &opts.app, &abis).map(drop)
}

pub fn run(opts: &Options) -> Result {
    let sdk = Sdk::find()?;
    let adb = sdk.adb()?;
    let serial = match &opts.serial {
        Some(serial) => serial.clone(),
        None => match online_devices(&adb)?.into_iter().next() {
            Some(serial) => serial,
            None => start_emulator(&sdk, &adb, opts.avd.as_deref())?,
        },
    };
    // The ABI is known as soon as the device is online, so the build overlaps the boot.
    let abis = if opts.abis.is_empty() {
        vec![device_abi(&adb, &serial)?]
    } else {
        opts.abis.clone()
    };
    let apk = build_apk(&sdk, &opts.app, &abis)?;
    wait_for_boot(&adb, &serial)?;
    exec(cmd(&adb).args(["-s", &serial, "install", "-r"]).arg(&apk))?;
    let component = format!("{PACKAGE}/{ACTIVITY}");
    exec(cmd(&adb).args(["-s", &serial, "shell", "am", "start", "-n", &component]))?;
    eprintln!("Running on {serial}. Logs: adb -s {serial} logcat");
    Ok(())
}

/// The ABI of an emulator that runs natively on this machine.
fn host_emulator_abi() -> &'static str {
    if std::env::consts::ARCH == "aarch64" {
        "arm64-v8a"
    } else {
        "x86_64"
    }
}

struct Sdk {
    home: PathBuf,
    ndk: PathBuf,
    build_tools: PathBuf,
}

impl Sdk {
    fn find() -> Result<Self> {
        let home = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .chain(default_sdk_dir())
            .find(|p| p.is_dir())
            .ok_or("Android SDK not found: install it with Android Studio or set ANDROID_HOME")?;
        let ndk = std::env::var_os("ANDROID_NDK_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .or_else(|| latest_version_dir(&home.join("ndk")))
            .ok_or_else(|| {
                format!(
                    "Android NDK not found in {}: install NDK 27.2.12479018 with the SDK manager \
                     or set ANDROID_NDK_HOME",
                    home.join("ndk").display()
                )
            })?;
        let build_tools = latest_version_dir(&home.join("build-tools"))
            .ok_or("Android SDK build-tools not found: install them with the SDK manager")?;
        Ok(Sdk {
            home,
            ndk,
            build_tools,
        })
    }

    fn tool(dir: &Path, name: &str) -> Result<PathBuf> {
        tool_in(dir, name).ok_or_else(|| format!("`{name}` not found in {}", dir.display()).into())
    }

    fn build_tool(&self, name: &str) -> Result<PathBuf> {
        Self::tool(&self.build_tools, name)
    }

    fn adb(&self) -> Result<PathBuf> {
        Self::tool(&self.home.join("platform-tools"), "adb")
    }

    fn emulator(&self) -> Result<PathBuf> {
        Self::tool(&self.home.join("emulator"), "emulator")
    }
}

fn default_sdk_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Android").join("Sdk"))
    } else if cfg!(target_os = "macos") {
        Some(home().join("Library/Android/sdk"))
    } else {
        Some(home().join("Android/Sdk"))
    }
}

fn build_apk(sdk: &Sdk, app: &str, abis: &[String]) -> Result<PathBuf> {
    let out = root().join("target").join("android");
    let libs = out.join("lib");
    if out.exists() {
        fs::remove_dir_all(&out)?;
    }
    fs::create_dir_all(&libs)?;

    for abi in abis {
        exec(
            cargo()
                .args(["ndk", "-t", abi, "--platform", MIN_SDK, "-o"])
                .arg(&libs)
                .args(["build", "-p", app, "--lib", "--release"])
                .env("ANDROID_HOME", &sdk.home)
                .env("ANDROID_NDK_HOME", &sdk.ndk),
        )?;
    }

    // The activity loads the app's library by name: lib<name>.so.
    let manifest = out.join("AndroidManifest.xml");
    let template = fs::read_to_string(root().join("android").join("AndroidManifest.xml"))?;
    fs::write(
        &manifest,
        template.replace(LIB_NAME_PLACEHOLDER, &app.replace('-', "_")),
    )?;

    let platform_jar = sdk
        .home
        .join("platforms")
        .join(format!("android-{TARGET_SDK}"))
        .join("android.jar");
    if !platform_jar.is_file() {
        bail!("Android platform {TARGET_SDK} not found: install `platforms;android-{TARGET_SDK}` with the SDK manager");
    }
    let resources = out.join("resources.apk");
    exec(
        cmd(sdk.build_tool("aapt2")?)
            .arg("link")
            .arg("-o")
            .arg(&resources)
            .arg("-I")
            .arg(&platform_jar)
            .arg("--manifest")
            .arg(&manifest)
            .args([
                "--min-sdk-version",
                MIN_SDK,
                "--target-sdk-version",
                TARGET_SDK,
            ]),
    )?;
    let base = out.join("base.apk");
    add_native_libs(&resources, &libs, &base)?;

    let aligned = out.join("aligned.apk");
    exec(
        cmd(sdk.build_tool("zipalign")?)
            .args(["-p", "-f", "4"])
            .arg(&base)
            .arg(&aligned),
    )?;

    let apk = out.join("morpho-demo.apk");
    exec(
        cmd(sdk.build_tool("apksigner")?)
            .args(["sign", "--ks"])
            .arg(debug_keystore()?)
            .args([
                "--ks-pass",
                "pass:android",
                "--key-pass",
                "pass:android",
                "--out",
            ])
            .arg(&apk)
            .arg(&aligned),
    )?;
    eprintln!("Built {}", apk.display());
    Ok(apk)
}

/// Writes `out`: the entries of the aapt2 output, copied unchanged, then `lib/<abi>/*.so`
/// uncompressed, so Android can map them in place (zipalign then page-aligns them).
///
/// A fresh archive rather than appending to aapt2's: appending rewrites the central
/// directory, so its headers stop matching aapt2's local ones and zipalign warns.
fn add_native_libs(resources: &Path, libs: &Path, out: &Path) -> Result {
    let mut input = zip::ZipArchive::new(fs::File::open(resources)?)?;
    let mut zip = zip::ZipWriter::new(fs::File::create(out)?);
    for i in 0..input.len() {
        zip.raw_copy_file(input.by_index_raw(i)?)?;
    }
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for abi_dir in sorted_dir(libs)? {
        for lib in sorted_dir(&abi_dir)? {
            let name = format!("lib/{}/{}", file_name(&abi_dir), file_name(&lib));
            zip.start_file(name, stored)?;
            io::copy(&mut fs::File::open(&lib)?, &mut zip)?;
        }
    }
    zip.finish()?;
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

/// A JDK tool from JAVA_HOME, Android Studio's bundled JDK, or PATH.
fn java_tool(name: &str) -> Result<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("JAVA_HOME")
        .map(|h| PathBuf::from(h).join("bin"))
        .into_iter()
        .collect();
    if cfg!(windows) {
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            dirs.push(PathBuf::from(pf).join(r"Android\Android Studio\jbr\bin"));
        }
    } else if cfg!(target_os = "macos") {
        dirs.push("/Applications/Android Studio.app/Contents/jbr/Contents/Home/bin".into());
    }
    dirs.iter()
        .find_map(|d| tool_in(d, name))
        .or_else(|| which(name))
        .ok_or_else(|| {
            format!("`{name}` not found: install a JDK (17 or newer) or set JAVA_HOME").into()
        })
}

/// Serials of devices and emulators that adb can talk to.
fn online_devices(adb: &Path) -> Result<Vec<String>> {
    let list = capture(cmd(adb).arg("devices"))?;
    Ok(list
        .lines()
        .skip(1)
        .filter_map(
            |line| match line.split_whitespace().collect::<Vec<_>>()[..] {
                [serial, "device", ..] => Some(serial.to_string()),
                _ => None,
            },
        )
        .collect())
}

fn start_emulator(sdk: &Sdk, adb: &Path, avd: Option<&str>) -> Result<String> {
    let emulator = sdk.emulator()?;
    let avd = match avd {
        Some(avd) => avd.to_string(),
        None => capture(cmd(&emulator).arg("-list-avds"))?
            .lines()
            .map(str::trim)
            // Skip the emulator's own `INFO | ...` log lines.
            .find(|line| !line.is_empty() && !line.contains('|'))
            .map(str::to_string)
            .ok_or("no Android emulator found: create one in Android Studio's Device Manager")?,
    };
    eprintln!("Starting emulator {avd}");
    cmd(&emulator)
        .args(["-avd", &avd])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start the emulator: {e}"))?;

    let start = Instant::now();
    loop {
        if let Some(serial) = online_devices(adb)?
            .into_iter()
            .find(|s| s.starts_with("emulator-"))
        {
            return Ok(serial);
        }
        if start.elapsed() > Duration::from_secs(180) {
            bail!("emulator {avd} did not come online within 3 minutes");
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn getprop(adb: &Path, serial: &str, prop: &str) -> Result<String> {
    Ok(
        capture(cmd(adb).args(["-s", serial, "shell", "getprop", prop]))?
            .trim()
            .to_string(),
    )
}

fn device_abi(adb: &Path, serial: &str) -> Result<String> {
    let abi = getprop(adb, serial, "ro.product.cpu.abi")?;
    if !ABIS.contains(&abi.as_str()) {
        bail!("device {serial} reports unsupported ABI `{abi}`");
    }
    Ok(abi)
}

fn wait_for_boot(adb: &Path, serial: &str) -> Result {
    let start = Instant::now();
    while getprop(adb, serial, "sys.boot_completed").unwrap_or_default() != "1" {
        if start.elapsed() > Duration::from_secs(300) {
            bail!("{serial} did not finish booting within 5 minutes");
        }
        thread::sleep(Duration::from_secs(2));
    }
    Ok(())
}
