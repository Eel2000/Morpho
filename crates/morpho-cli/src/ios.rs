//! `cargo xtask ios build|run`: iOS simulator apps without an Xcode project.
//!
//! The app crate is built as a static library (`cargo rustc --crate-type
//! staticlib`) and linked by swiftc with the Swift template in
//! `crates/morpho-ios/ios` (an app and a scene delegate that call
//! `morpho_start`; the host itself is Rust). Its asset catalog (app icon, launch screen) is
//! compiled with actool, and the bundle `target/ios/<app>/<app>.app` is
//! ad-hoc signed for the simulator.
//!
//! An app may override the host's defaults in `examples/<app>/ios/`:
//! `Info.plist` (a template, see the host's copy) and `Assets.xcassets`
//! (needs `AppIcon`, `MorphoLaunchLogo` and `MorphoLaunchBackground`).

use std::fs;
use std::path::{Path, PathBuf};

use crate::bail;
use crate::util::{capture, cargo, cmd, exec, parse_flags, take_switches, target_dir, Result};

const FRAMEWORKS: [&str; 9] = [
    "UIKit",
    "Metal",
    "QuartzCore",
    "CoreGraphics",
    "CoreText",
    "CoreFoundation",
    "Foundation",
    "ImageIO",
    "MobileCoreServices",
];

const MIN_IOS: &str = "15.0";

#[derive(Clone)]
pub struct Options {
    app: String,
    device: Option<String>,
    release: bool,
    /// Attach LLDB at launch (`run --debug`).
    debug: bool,
    /// Like `debug`, for an editor's debugger (`run --debug-server`).
    debug_server: bool,
    /// Return once the app starts instead of showing its output.
    detach: bool,
    /// Rebuild, reinstall and relaunch on each change (`run --watch`).
    watch: bool,
}

impl Options {
    pub fn parse(args: &[&str]) -> Result<Self> {
        let ([release, debug, detach, watch, debug_server], args) = take_switches(
            args,
            [
                "--release",
                "--debug",
                "--detach",
                "--watch",
                "--debug-server",
            ],
        );
        let mut opts = Options {
            app: crate::layout::default_app(),
            device: None,
            release,
            debug: debug || debug_server,
            debug_server,
            detach,
            watch,
        };
        for (flag, value) in parse_flags(&args, &["--app", "--device"])? {
            match flag {
                "--app" => opts.app = value.to_string(),
                _ => opts.device = Some(value.to_string()),
            }
        }
        Ok(opts)
    }
}

/// `run --watch`: builds, installs and launches, then does it again on
/// each change, showing the app's unified log throughout.
fn watch(opts: &Options) -> Result {
    if opts.debug {
        bail!("--watch and --debug do not go together");
    }
    let mut once = opts.clone();
    once.watch = false;
    once.detach = true;
    let mut log: Option<std::process::Child> = None;
    crate::watch::run(&opts.app, || {
        run(&once)?;
        if log.is_none() {
            // By subsystem, so it outlives each relaunch.
            let subsystem = format!("subsystem == \"{}\"", bundle_id(&opts.app));
            log = Some(
                cmd("xcrun")
                    .args([
                        "simctl", "spawn", "booted", "log", "stream", "--style", "compact",
                    ])
                    .args(["--level", "debug", "--predicate"])
                    .arg(subsystem)
                    .spawn()?,
            );
        }
        Ok(())
    })
}

/// An app crate and what the bundle needs to know about it.
struct App {
    /// Cargo package name.
    name: String,
    /// `lib<lib_name>.a`.
    lib_name: String,
    /// `dev.morpho.<name>`, like the Android application ID (bundle IDs
    /// allow `-` but not `_`).
    bundle_id: String,
    /// The permissions it declares: their sentences go in the Info.plist.
    device: crate::device::Device,
}

impl App {
    fn new(name: &str) -> Self {
        App {
            name: name.to_string(),
            lib_name: name.replace('-', "_"),
            bundle_id: bundle_id(name),
            device: Default::default(),
        }
    }

    /// The app's own iOS files, if any: `examples/<app>/ios/<file>`.
    fn own(&self, file: &str) -> Option<PathBuf> {
        let path = crate::layout::get()
            .app_dir(&self.name)
            .join("ios")
            .join(file);
        path.exists().then_some(path)
    }
}

fn bundle_id(name: &str) -> String {
    format!("dev.morpho.{}", name.replace('_', "-"))
}

/// The host's Swift sources, header, Info.plist template and assets.
fn host_dir() -> PathBuf {
    crate::layout::get().ios_host()
}

/// Fills the `$(...)` values of an Info.plist template.
fn fill_plist(template: &str, app: &App, platform: &str) -> String {
    let plist = template
        .replace("$(BUNDLE_ID)", &app.bundle_id)
        .replace("$(APP_NAME)", &app.name)
        .replace("$(EXECUTABLE)", &app.name)
        .replace("$(PLATFORM)", platform);
    app.device.fill_plist(&plist)
}

fn require_mac() -> Result {
    if !cfg!(target_os = "macos") {
        bail!("iOS builds need a Mac with Xcode");
    }
    Ok(())
}

pub fn build(opts: &Options) -> Result<PathBuf> {
    require_mac()?;
    let mut app = App::new(&opts.app);
    app.device = crate::device::Device::of(&app.name)?;
    let (rust_target, swift_target) = if std::env::consts::ARCH == "aarch64" {
        ("aarch64-apple-ios-sim", "arm64-apple-ios15.0-simulator")
    } else {
        ("x86_64-apple-ios", "x86_64-apple-ios15.0-simulator")
    };
    let profile = if opts.release { "release" } else { "debug" };
    let mut rustc = cargo();
    rustc.args([
        "rustc",
        "-p",
        &app.name,
        "--lib",
        "--crate-type",
        "staticlib",
    ]);
    rustc.args(["--target", rust_target]);
    if opts.release {
        rustc.arg("--release");
    }
    exec(&mut rustc)?;

    let out = target_dir().join("ios").join(&app.name);
    let bundle = out.join(format!("{}.app", app.name));
    if bundle.exists() {
        fs::remove_dir_all(&bundle)?;
    }
    fs::create_dir_all(&bundle)?;

    let sdk = capture(cmd("xcrun").args(["--sdk", "iphonesimulator", "--show-sdk-path"]))?;
    let static_lib = target_dir()
        .join(rust_target)
        .join(profile)
        .join(format!("lib{}.a", app.lib_name));
    let host = host_dir();
    // `--sdk` also points the linker at the simulator SDK (without it clang
    // warns that it links against the macOS sysroot).
    let mut swiftc = cmd("xcrun");
    swiftc
        .args(["--sdk", "iphonesimulator", "swiftc", "-sdk", sdk.trim()])
        .args(["-target", swift_target])
        .arg("-import-objc-header")
        .arg(host.join("Morpho.h"))
        .arg(if opts.release { "-O" } else { "-Onone" })
        .arg("-o")
        .arg(bundle.join(&app.name))
        .arg(host.join("main.swift"))
        .arg(static_lib)
        .args(["-lc++", "-lz"]);
    for framework in FRAMEWORKS {
        swiftc.args(["-framework", framework]);
    }
    exec(&mut swiftc)?;

    let template_path = app
        .own("Info.plist")
        .unwrap_or_else(|| host.join("Info.plist"));
    let template = fs::read_to_string(&template_path)?;
    let plist = bundle.join("Info.plist");
    fs::write(&plist, fill_plist(&template, &app, "iPhoneSimulator"))?;

    let assets = app
        .own("Assets.xcassets")
        .unwrap_or_else(|| host.join("Assets.xcassets"));
    compile_assets(&assets, &bundle, &out, &plist)?;

    exec(
        cmd("codesign")
            .args(["--force", "--sign", "-"])
            .arg(&bundle),
    )?;
    eprintln!("Built {}", bundle.display());
    Ok(bundle)
}

/// Compiles the asset catalog into `Assets.car` and the icon files, and
/// merges the icon keys actool reports into the bundle's Info.plist.
fn compile_assets(assets: &Path, bundle: &Path, out: &Path, plist: &Path) -> Result {
    let partial = out.join("assets-info.plist");
    exec(
        cmd("xcrun")
            .arg("actool")
            .arg(assets)
            .arg("--compile")
            .arg(bundle)
            .args(["--platform", "iphonesimulator"])
            .args(["--minimum-deployment-target", MIN_IOS])
            .args(["--app-icon", "AppIcon"])
            .args(["--target-device", "iphone", "--target-device", "ipad"])
            .args([
                "--output-format",
                "human-readable-text",
                "--notices",
                "--warnings",
            ])
            .arg("--output-partial-info-plist")
            .arg(&partial),
    )?;
    exec(
        cmd("/usr/libexec/PlistBuddy")
            .arg("-c")
            .arg(format!("Merge {}", partial.display()))
            .arg(plist),
    )
}

pub fn run(opts: &Options) -> Result {
    require_mac()?;
    if opts.watch {
        return watch(opts);
    }
    let app = build(opts)?;
    let devices = simulators()?;
    let device = match &opts.device {
        Some(wanted) => devices
            .iter()
            .find(|d| d.name == *wanted || d.udid == *wanted)
            .ok_or_else(|| {
                format!("no simulator named `{wanted}`; see `xcrun simctl list devices`")
            })?,
        None => devices
            .iter()
            .find(|d| d.booted)
            .or_else(|| newest_iphone(&devices))
            .ok_or(
                "no iPhone simulator found: add one in Xcode (Window > Devices and Simulators)",
            )?,
    };

    if !device.booted {
        exec(cmd("xcrun").args(["simctl", "boot", &device.udid]))?;
    }
    exec(cmd("open").args(["-a", "Simulator"]))?;
    exec(cmd("xcrun").args(["simctl", "bootstatus", &device.udid, "-b"]))?;
    exec(
        cmd("xcrun")
            .args(["simctl", "install", &device.udid])
            .arg(&app),
    )?;
    let bundle = bundle_id(&opts.app);
    // Restarts the app if it is already running, as `android run` does.
    let mut launch = cmd("xcrun");
    launch.args(["simctl", "launch", "--terminate-running-process"]);

    if opts.debug {
        // The app stops before its first instruction until LLDB attaches.
        let out = capture(launch.args(["--wait-for-debugger", &device.udid, &bundle]))?;
        let pid = launched_pid(&out).ok_or_else(|| format!("no pid in `{}`", out.trim()))?;
        eprintln!(
            "{bundle} (pid {pid}) on {} is waiting for the debugger. \
             In LLDB: set breakpoints, then `continue`.",
            device.name
        );
        if opts.debug_server {
            // The simulator's app is a process on this Mac: attach by pid.
            crate::debug_server::announce_and_wait(serde_json::json!({
                "platform": "ios-simulator",
                "pid": pid,
                "app": opts.app,
                "initCommands": [],
            }));
            return Ok(());
        }
        // rust-lldb: LLDB with the Rust toolchain's pretty-printers.
        exec(cmd("rust-lldb").args(["-o", &format!("process attach --pid {pid}")]))?;
        return Ok(());
    }

    if opts.detach {
        exec(launch.args([&device.udid, &bundle]))?;
        eprintln!("Running on {} ({})", device.name, device.udid);
        return Ok(());
    }

    // Like `cargo run`: the app's `log` records (unified log) and its stdout
    // and stderr, until the app exits or Ctrl-C.
    let mut log = cmd("xcrun")
        .args([
            "simctl",
            "spawn",
            &device.udid,
            "log",
            "stream",
            "--style",
            "compact",
        ])
        .args(["--level", "debug", "--predicate"])
        .arg(format!("subsystem == \"{bundle}\""))
        .spawn()?;
    eprintln!(
        "Running on {} ({}); showing its output, Ctrl-C stops the app",
        device.name, device.udid
    );
    let status = launch
        .args(["--console-pty", &device.udid, &bundle])
        .status();
    log.kill().ok();
    status?;
    Ok(())
}

/// The pid in `simctl launch` output: `dev.morpho.counter: 4242`.
fn launched_pid(out: &str) -> Option<u32> {
    out.lines()
        .find_map(|line| line.rsplit_once(": "))
        .and_then(|(_, pid)| pid.trim().parse().ok())
}

struct Simulator {
    name: String,
    udid: String,
    booted: bool,
    /// Position of its iOS runtime in `simctl list`, which lists older runtimes first.
    runtime: usize,
}

/// Available iOS simulators, parsed from `xcrun simctl list devices available`.
fn simulators() -> Result<Vec<Simulator>> {
    let list = capture(cmd("xcrun").args(["simctl", "list", "devices", "available"]))?;
    Ok(parse_simulators(&list))
}

fn parse_simulators(list: &str) -> Vec<Simulator> {
    let mut devices = Vec::new();
    let mut runtime = 0;
    let mut is_ios = false;
    for line in list.lines() {
        if let Some(header) = line.strip_prefix("-- ") {
            runtime += 1;
            is_ios = header.starts_with("iOS");
            continue;
        }
        if !is_ios {
            continue;
        }
        // "    iPhone 16 Pro (UDID) (Shutdown)"; names may hold parentheses too.
        let parsed = line.trim().strip_suffix(')').and_then(|l| {
            let (rest, state) = l.rsplit_once(" (")?;
            let (name, udid) = rest.strip_suffix(')')?.rsplit_once(" (")?;
            Some((name, udid, state))
        });
        if let Some((name, udid, state)) = parsed {
            devices.push(Simulator {
                name: name.to_string(),
                udid: udid.to_string(),
                booted: state == "Booted",
                runtime,
            });
        }
    }
    devices
}

/// The first iPhone of the newest iOS runtime.
fn newest_iphone(devices: &[Simulator]) -> Option<&Simulator> {
    let newest = devices
        .iter()
        .filter(|d| d.name.starts_with("iPhone"))
        .map(|d| d.runtime)
        .max()?;
    devices
        .iter()
        .find(|d| d.runtime == newest && d.name.starts_with("iPhone"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "\
== Devices ==
-- iOS 17.5 --
    iPhone 15 (11111111-1111-1111-1111-111111111111) (Shutdown)
-- iOS 18.2 --
    iPhone 16 Pro (22222222-2222-2222-2222-222222222222) (Shutdown)
    iPad Pro 11-inch (M4) (33333333-3333-3333-3333-333333333333) (Booted)
-- watchOS 11.2 --
    Apple Watch Series 10 (46mm) (44444444-4444-4444-4444-444444444444) (Shutdown)
";

    #[test]
    fn parses_ios_simulators_only() {
        let devices = parse_simulators(LIST);
        let names: Vec<_> = devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            names,
            ["iPhone 15", "iPhone 16 Pro", "iPad Pro 11-inch (M4)"]
        );
        assert_eq!(devices[2].udid, "33333333-3333-3333-3333-333333333333");
        assert!(devices[2].booted && !devices[1].booted);
    }

    #[test]
    fn bundle_ids_and_plist_values() {
        assert_eq!(bundle_id("my_app"), "dev.morpho.my-app");
        let app = App::new("my_app");
        assert_eq!(app.lib_name, "my_app");
        let plist = fill_plist(
            "<string>$(BUNDLE_ID)</string><string>$(EXECUTABLE)</string><string>$(PLATFORM)</string>",
            &app,
            "iPhoneSimulator",
        );
        assert_eq!(
            plist,
            "<string>dev.morpho.my-app</string><string>my_app</string><string>iPhoneSimulator</string>"
        );
    }

    #[test]
    fn release_is_a_switch() {
        let opts = Options::parse(&["--release", "--app", "demo"]).unwrap();
        assert!(opts.release);
        assert_eq!(opts.app, "demo");
    }

    #[test]
    fn debug_and_detach_are_switches() {
        let opts = Options::parse(&["--debug", "--device", "iPhone 16", "--detach"]).unwrap();
        assert!(opts.debug && opts.detach && !opts.release);
        assert_eq!(opts.device.as_deref(), Some("iPhone 16"));
    }

    #[test]
    fn reads_the_launched_pid() {
        assert_eq!(launched_pid("dev.morpho.counter: 4242\n"), Some(4242));
        assert_eq!(launched_pid("An error was encountered"), None);
    }

    #[test]
    fn picks_the_newest_runtime_iphone() {
        let devices = parse_simulators(LIST);
        assert_eq!(newest_iphone(&devices).unwrap().name, "iPhone 16 Pro");
    }
}
