//! `cargo xtask android build|run|release`.
//!
//! Two ways to build, one Kotlin host (`dev.morpho`, in the morpho-android crate):
//!
//! - **Fast path** (default for `build` and `run`, no Gradle): cargo-ndk builds the
//!   Rust library; kotlinc + d8 compile the host to a DEX that is cached until the
//!   host sources change; aapt2, zipalign and apksigner package a debug APK.
//! - **Gradle** (`examples/<app>/android`): used by `release`, and by `build` / `run`
//!   when the app's Gradle project needs it (see [`gradle::GradleProject::reason`]).
//!
//! `run` hot-swaps: when the installed app already has the same manifest and host,
//! only the new `lib<app>.so` is pushed into the app's files and the activity is
//! restarted. `MorphoActivity` loads that copy in debuggable builds.

mod debug;
mod fast;
mod gradle;
mod kotlin;
mod verifier;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use crate::bail;
use crate::util::{
    capture, cmd, exec, home, parse_flags, take_switches, target_dir, tool_in, which, Result,
};
use gradle::GradleProject;

/// The activity every Morpho app launches (the Kotlin host).
const ACTIVITY: &str = "dev.morpho.MorphoActivity";
const ABIS: [&str; 4] = ["arm64-v8a", "armeabi-v7a", "x86_64", "x86"];
/// Lowest Android version supported (API level), as in the Gradle projects.
const MIN_SDK: &str = "26";
/// The SDK platform the fast path compiles and links against.
const COMPILE_SDK: &str = "36";
/// The NDK the Gradle projects pin; preferred when several are installed.
const NDK_VERSION: &str = "27.2.12479018";

#[derive(Clone)]
pub struct Options {
    /// The app's Cargo package.
    app: String,
    abis: Vec<String>,
    avd: Option<String>,
    serial: Option<String>,
    /// Reinstall the whole APK even if a hot-swap would do.
    full: bool,
    /// Build without optimisations and attach LLDB (`run --debug`).
    debug: bool,
    /// Like `debug`, for an editor's debugger: print how to attach
    /// instead of opening LLDB (`run --debug-server`).
    debug_server: bool,
    /// Return once the app starts instead of showing its log.
    detach: bool,
    /// Rebuild and restart on each change (`run --watch`).
    watch: bool,
    /// Set by the watch loop for each of its runs.
    in_watch: bool,
}

impl Options {
    pub fn parse(args: &[&str]) -> Result<Self> {
        let ([full, debug, detach, watch, debug_server], rest) = take_switches(
            args,
            ["--full", "--debug", "--detach", "--watch", "--debug-server"],
        );
        let mut opts = Options {
            app: crate::layout::default_app(),
            abis: Vec::new(),
            avd: None,
            serial: None,
            full,
            debug: debug || debug_server,
            debug_server,
            detach,
            watch,
            in_watch: false,
        };
        for (flag, value) in parse_flags(&rest, &["--app", "--abi", "--avd", "--serial"])? {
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

/// An app crate and what the build needs to know about it.
pub struct App {
    /// Cargo package name.
    name: String,
    /// The library the activity loads: `lib<lib_name>.so`.
    lib_name: String,
    /// Android application ID.
    package: String,
    /// The name under the launcher icon.
    label: String,
    /// What its networking needs in the APK.
    network: verifier::Network,
    /// The permissions it declares (`[package.metadata.morpho]`).
    device: crate::device::Device,
    gradle: Option<GradleProject>,
}

impl App {
    /// The application ID and label come from the app's Gradle project when it
    /// has one, so both build paths install the same app.
    fn new(name: &str) -> Result<Self> {
        let gradle = GradleProject::find(name);
        let lib_name = name.replace('-', "_");
        let package = match &gradle {
            Some(project) => project.application_id()?,
            None => format!("dev.morpho.{lib_name}"),
        };
        let label = gradle
            .as_ref()
            .and_then(GradleProject::label)
            .unwrap_or_else(|| name.to_string());
        Ok(App {
            name: name.to_string(),
            lib_name,
            package,
            label,
            network: verifier::Network::of(name)?,
            device: crate::device::Device::of(name)?,
            gradle,
        })
    }

    /// Why this app must be built with Gradle, if it must.
    fn gradle_reason(&self) -> Option<(&GradleProject, String)> {
        let project = self.gradle.as_ref()?;
        project.reason().map(|reason| (project, reason))
    }

    /// Build output of the fast path: `target/android/<app>`.
    fn out_dir(&self) -> PathBuf {
        target_dir().join("android").join(&self.name)
    }
}

pub fn build(opts: &Options) -> Result {
    let sdk = Sdk::find()?;
    let app = App::new(&opts.app)?;
    let abis = if opts.abis.is_empty() {
        vec![host_emulator_abi().to_string()]
    } else {
        opts.abis.clone()
    };
    let apk = match app.gradle_reason() {
        Some((project, reason)) => {
            eprintln!("Building with Gradle: {reason}");
            project.assemble_debug(&sdk, &abis)?
        }
        None => {
            fast::build_libs(&sdk, &app, &abis, opts.debug)?;
            let host = fast::host_dex(&sdk, &app)?;
            fast::package(&sdk, &app, &abis, &host)?
        }
    };
    eprintln!("Built {}", apk.display());
    Ok(())
}

pub fn release(opts: &Options) -> Result {
    let sdk = Sdk::find()?;
    let app = App::new(&opts.app)?;
    let Some(project) = &app.gradle else {
        bail!(
            "release builds go through Gradle, and `{}` has no Gradle project \
             (expected {}; copy examples/counter/android from the Morpho repository)",
            app.name,
            crate::layout::get()
                .app_dir(&app.name)
                .join("android")
                .display()
        );
    };
    let bundle = project.bundle_release(&sdk, &opts.abis)?;
    eprintln!(
        "Built {} (unsigned: add a release signingConfig to sign it)",
        bundle.display()
    );
    Ok(())
}

pub fn run(opts: &Options) -> Result {
    if opts.watch && !opts.in_watch {
        return watch(opts);
    }
    let sdk = Sdk::find()?;
    let adb = sdk.adb()?;
    let app = App::new(&opts.app)?;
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
    let device = Device {
        adb: &adb,
        serial: &serial,
        package: &app.package,
    };

    if let Some((project, reason)) = app.gradle_reason() {
        if opts.debug {
            bail!("--debug needs the fast path, and this app builds with Gradle ({reason})");
        }
        eprintln!("Building with Gradle: {reason}");
        let apk = project.assemble_debug(&sdk, &abis)?;
        wait_for_boot(&adb, &serial)?;
        device.install(&apk)?;
        fs::remove_file(installed_marker(&app, &serial)).ok();
        device.start()?;
        return device.follow(opts);
    }

    fast::build_libs(&sdk, &app, &abis, opts.debug)?;
    let host = fast::host_dex(&sdk, &app)?;
    let fingerprint = fast::fingerprint(&app, &abis, &host)?;
    let marker = installed_marker(&app, &serial);
    wait_for_boot(&adb, &serial)?;

    let start = Instant::now();
    let same_apk = fs::read_to_string(&marker).is_ok_and(|f| f == fingerprint);
    if !opts.full && same_apk && device.is_installed()? {
        match device.hot_swap(&fast::lib_path(&app, &abis[0])) {
            Ok(()) => {
                eprintln!(
                    "Hot-swapped lib{}.so in {:.1} s (--full reinstalls the APK)",
                    app.lib_name,
                    start.elapsed().as_secs_f32()
                );
                return launch(&sdk, &app, &device, &abis[0], opts);
            }
            Err(e) => eprintln!("Hot-swap failed ({e}); reinstalling"),
        }
    }

    let apk = fast::package(&sdk, &app, &abis, &host)?;
    device.install(&apk)?;
    fs::create_dir_all(app.out_dir())?;
    fs::write(&marker, fingerprint)?;
    launch(&sdk, &app, &device, &abis[0], opts)
}

/// `run --watch`: runs the app, then rebuilds and restarts it on each
/// change, showing its log throughout. When only Rust changed, the new
/// library is pushed (the hot-swap) instead of reinstalling.
fn watch(opts: &Options) -> Result {
    if opts.debug {
        bail!("--watch and --debug do not go together");
    }
    let sdk = Sdk::find()?;
    let adb = sdk.adb()?;
    let package = App::new(&opts.app)?.package;
    let mut serial = opts.serial.clone();
    let mut log: Option<std::process::Child> = None;
    crate::watch::run(&opts.app, || {
        let mut once = opts.clone();
        once.in_watch = true;
        once.detach = true;
        once.serial = serial.clone();
        run(&once)?;
        if serial.is_none() {
            serial = online_devices(&adb)?.into_iter().next();
        }
        let Some(serial) = &serial else {
            return Ok(());
        };
        if let Some(mut old) = log.take() {
            old.kill().ok();
            old.wait().ok();
        }
        let device = Device {
            adb: &adb,
            serial,
            package: &package,
        };
        log = Some(device.spawn_log()?);
        Ok(())
    })
}

/// Starts the installed app, then shows its log or debugs it.
fn launch(sdk: &Sdk, app: &App, device: &Device<'_>, abi: &str, opts: &Options) -> Result {
    if opts.debug_server {
        return debug::serve(sdk, device, &fast::lib_path(app, abi), abi);
    }
    if opts.debug {
        return debug::run(sdk, device, &fast::lib_path(app, abi), abi);
    }
    device.start()?;
    device.follow(opts)
}

/// Remembers which manifest and host a device has installed, so the next `run`
/// knows whether pushing the library is enough.
fn installed_marker(app: &App, serial: &str) -> PathBuf {
    let safe: String = serial
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    app.out_dir().join(format!("installed-{safe}.txt"))
}

struct Device<'a> {
    adb: &'a Path,
    serial: &'a str,
    package: &'a str,
}

impl Device<'_> {
    fn shell(&self) -> std::process::Command {
        let mut c = cmd(self.adb);
        c.args(["-s", self.serial, "shell"]);
        c
    }

    fn is_installed(&self) -> Result<bool> {
        let out = self.shell().args(["pm", "path", self.package]).output()?;
        Ok(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("package:"))
    }

    /// Installs the APK and drops any hot-swapped library, which is older than it.
    fn install(&self, apk: &Path) -> Result {
        exec(
            cmd(self.adb)
                .args(["-s", self.serial, "install", "-r"])
                .arg(apk),
        )?;
        self.shell()
            .arg(format!("run-as {} rm -rf files/morpho", self.package))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .ok();
        Ok(())
    }

    /// Copies `lib` into the app's `files/morpho/`, where a debuggable
    /// `MorphoActivity` loads it instead of the APK's copy.
    fn hot_swap(&self, lib: &Path) -> Result {
        let name = lib
            .file_name()
            .ok_or("bad library path")?
            .to_string_lossy()
            .into_owned();
        let tmp = format!("/data/local/tmp/morpho-{name}");
        exec(
            cmd(self.adb)
                .args(["-s", self.serial, "push", "-q"])
                .arg(lib)
                .arg(&tmp),
        )?;
        let copied = capture(self.shell().arg(format!(
            "run-as {pkg} sh -c 'mkdir -p files/morpho && cp {tmp} files/morpho/{name}.part \
             && mv files/morpho/{name}.part files/morpho/{name}' && echo copied",
            pkg = self.package
        )));
        self.shell().args(["rm", "-f", &tmp]).status().ok();
        match copied {
            Ok(out) if out.contains("copied") => Ok(()),
            Ok(out) => bail!("run-as could not copy the library: {}", out.trim()),
            Err(e) => Err(e),
        }
    }

    /// Stops the app if it runs, then launches it.
    fn start(&self) -> Result {
        let component = format!("{}/{ACTIVITY}", self.package);
        exec(self.shell().args(start_args(&component)))?;
        eprintln!("Running on {}", self.serial);
        Ok(())
    }

    /// The app's process ID, once it has one (up to 10 s).
    fn pid(&self) -> Result<String> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            let out = self.shell().args(["pidof", self.package]).output()?;
            let pid = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !pid.is_empty() {
                return Ok(pid);
            }
            thread::sleep(Duration::from_millis(100));
        }
        bail!("{} did not start (see adb logcat)", self.package)
    }

    /// Shows the app's log (its `log` records, stdout, stderr and crashes)
    /// until Ctrl-C, like `cargo run`; the app keeps running. `--detach`
    /// returns at once.
    fn follow(&self, opts: &Options) -> Result {
        if opts.in_watch {
            return Ok(());
        }
        if opts.detach {
            eprintln!(
                "Logs: adb -s {} logcat --pid=$(adb -s {} shell pidof {})",
                self.serial, self.serial, self.package
            );
            return Ok(());
        }
        let pid = self.pid()?;
        eprintln!(
            "Showing the log of {} (pid {pid}); Ctrl-C stops showing it",
            self.package
        );
        self.logcat(&pid).status()?;
        Ok(())
    }

    /// The app's log in the background, for `run --watch`.
    fn spawn_log(&self) -> Result<std::process::Child> {
        let pid = self.pid()?;
        Ok(self.logcat(&pid).spawn()?)
    }

    fn logcat(&self, pid: &str) -> std::process::Command {
        let mut c = cmd(self.adb);
        c.args([
            "-s",
            self.serial,
            "logcat",
            "-v",
            "color",
            "-v",
            "brief",
            "--pid",
            pid,
        ]);
        c
    }
}

/// The ABI of an emulator that runs natively on this machine.
fn host_emulator_abi() -> &'static str {
    if std::env::consts::ARCH == "aarch64" {
        "arm64-v8a"
    } else {
        "x86_64"
    }
}

pub struct Sdk {
    home: PathBuf,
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
        Ok(Sdk { home })
    }

    fn tool(dir: &Path, name: &str) -> Result<PathBuf> {
        tool_in(dir, name).ok_or_else(|| format!("`{name}` not found in {}", dir.display()).into())
    }

    fn adb(&self) -> Result<PathBuf> {
        Self::tool(&self.home.join("platform-tools"), "adb")
    }

    fn emulator(&self) -> Result<PathBuf> {
        Self::tool(&self.home.join("emulator"), "emulator")
    }

    /// ANDROID_NDK_HOME, else the pinned NDK, else the newest installed one.
    fn ndk(&self) -> Result<PathBuf> {
        let dir = self.home.join("ndk");
        std::env::var_os("ANDROID_NDK_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .or_else(|| Some(dir.join(NDK_VERSION)).filter(|p| p.is_dir()))
            .or_else(|| latest_version_dir(&dir))
            .ok_or_else(|| {
                format!(
                    "Android NDK not found in {}: install NDK {NDK_VERSION} with the SDK manager \
                     or set ANDROID_NDK_HOME",
                    dir.display()
                )
                .into()
            })
    }

    fn build_tools(&self) -> Result<PathBuf> {
        latest_version_dir(&self.home.join("build-tools")).ok_or_else(|| {
            "Android SDK build-tools not found: install them with the SDK manager".into()
        })
    }

    fn build_tool(&self, name: &str) -> Result<PathBuf> {
        Self::tool(&self.build_tools()?, name)
    }

    fn platform_jar(&self) -> Result<PathBuf> {
        let jar = self
            .home
            .join("platforms")
            .join(format!("android-{COMPILE_SDK}"))
            .join("android.jar");
        if !jar.is_file() {
            bail!(
                "Android platform {COMPILE_SDK} not found: install `platforms;android-{COMPILE_SDK}` \
                 with the SDK manager"
            );
        }
        Ok(jar)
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

/// The subdirectory of `dir` with the highest version number, such as the newest NDK.
fn latest_version_dir(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir)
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

/// Lets a command find a JDK: kotlinc, d8, apksigner and Gradle all need one.
/// Uses JAVA_HOME or `java` on PATH if present, else Android Studio's bundled JDK.
fn with_jdk(c: &mut std::process::Command) -> Result<&mut std::process::Command> {
    if std::env::var_os("JAVA_HOME").is_none() && which("java").is_none() {
        let jdk = studio_jdk().ok_or(
            "no JDK found: install Android Studio or a JDK (17 or newer), or set JAVA_HOME",
        )?;
        c.env("JAVA_HOME", jdk);
    }
    Ok(c)
}

/// Android Studio's bundled JDK, if it is installed in the usual place.
fn studio_jdk() -> Option<PathBuf> {
    let jdk = if cfg!(windows) {
        PathBuf::from(std::env::var_os("ProgramFiles")?).join(r"Android\Android Studio\jbr")
    } else if cfg!(target_os = "macos") {
        PathBuf::from("/Applications/Android Studio.app/Contents/jbr/Contents/Home")
    } else {
        home().join("android-studio/jbr")
    };
    tool_in(&jdk.join("bin"), "java").map(|_| jdk)
}

/// A JDK tool (such as keytool) from JAVA_HOME, Android Studio's JDK, or PATH.
fn java_tool(name: &str) -> Result<PathBuf> {
    std::env::var_os("JAVA_HOME")
        .map(PathBuf::from)
        .into_iter()
        .chain(studio_jdk())
        .find_map(|jdk| tool_in(&jdk.join("bin"), name))
        .or_else(|| which(name))
        .ok_or_else(|| {
            format!("`{name}` not found: install a JDK (17 or newer) or set JAVA_HOME").into()
        })
}

/// What `morpho doctor` reports for Android: each check, and what to do
/// when it fails.
pub fn doctor_checks() -> Vec<(String, std::result::Result<String, String>)> {
    let mut checks = Vec::new();
    let sdk = Sdk::find().map_err(|e| e.to_string());
    checks.push((
        "Android SDK".to_string(),
        sdk.as_ref()
            .map(|s| s.home.display().to_string())
            .map_err(Clone::clone),
    ));
    if let Ok(sdk) = &sdk {
        checks.push((
            "Android NDK".to_string(),
            sdk.ndk()
                .map(|p| p.display().to_string())
                .map_err(|e| e.to_string()),
        ));
        checks.push((
            "adb".to_string(),
            sdk.adb()
                .map(|p| p.display().to_string())
                .map_err(|e| e.to_string()),
        ));
    }
    let jdk = std::env::var_os("JAVA_HOME")
        .map(|p| format!("JAVA_HOME = {}", PathBuf::from(p).display()))
        .or_else(|| which("java").map(|p| p.display().to_string()))
        .or_else(|| studio_jdk().map(|p| format!("Android Studio's JDK, {}", p.display())))
        .ok_or_else(|| {
            "no JDK: install Android Studio or a JDK (17 or newer), or set JAVA_HOME".to_string()
        });
    checks.push(("JDK".to_string(), jdk));
    checks.push((
        "cargo-ndk".to_string(),
        which("cargo-ndk")
            .map(|p| p.display().to_string())
            .ok_or_else(|| "not installed: cargo install cargo-ndk".to_string()),
    ));
    checks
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
    fn full_is_a_switch() {
        let opts = Options::parse(&["--full", "--abi", "x86_64"]).unwrap();
        assert!(opts.full);
        assert_eq!(opts.abis, ["x86_64"]);
    }
    #[test]
    fn debug_and_detach_are_switches() {
        let opts = Options::parse(&["--debug", "--serial", "emulator-5554", "--detach"]).unwrap();
        assert!(opts.debug && opts.detach && !opts.full);
        assert_eq!(opts.serial.as_deref(), Some("emulator-5554"));
    }
}

/// `am start` for the app, with the launcher's intent (MAIN, LAUNCHER), so
/// opening the app from its icon later finds this task's activity instead
/// of stacking a second one.
fn start_args(component: &str) -> [&str; 9] {
    [
        "am",
        "start",
        "-S",
        "-a",
        "android.intent.action.MAIN",
        "-c",
        "android.intent.category.LAUNCHER",
        "-n",
        component,
    ]
}

#[cfg(test)]
mod launch_tests {
    use super::*;

    #[test]
    fn the_app_starts_with_the_launchers_intent() {
        let args = start_args("dev.morpho.gallery/dev.morpho.MorphoActivity");
        assert!(args
            .windows(2)
            .any(|w| w == ["-a", "android.intent.action.MAIN"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["-c", "android.intent.category.LAUNCHER"]));
    }

    /// Two copies of the activity in one task make back show home twice.
    #[test]
    fn both_manifests_keep_one_activity() {
        let fast = include_str!("../../templates/AndroidManifest.xml");
        let gradle =
            include_str!("../../../../examples/counter/android/app/src/main/AndroidManifest.xml");
        for manifest in [fast, gradle] {
            assert!(manifest.contains(r#"android:launchMode="singleTop""#));
        }
    }
}
