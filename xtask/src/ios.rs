//! `cargo xtask ios build|run`: the simulator app without an Xcode project.
//!
//! The app crate is built as a static library (`cargo rustc --crate-type
//! staticlib`) and linked with the Swift host `ios/main.swift` by swiftc into
//! `target/ios/<app>/Morpho.app`, which is ad-hoc signed for the simulator.

use std::fs;
use std::path::PathBuf;

use crate::bail;
use crate::util::{capture, cargo, cmd, exec, parse_flags, root, Result};

const BUNDLE_ID: &str = "dev.morpho.demo";
const FRAMEWORKS: [&str; 7] = [
    "UIKit",
    "CoreGraphics",
    "CoreText",
    "CoreFoundation",
    "Foundation",
    "ImageIO",
    "MobileCoreServices",
];

pub struct Options {
    app: String,
    device: Option<String>,
}

impl Options {
    pub fn parse(args: &[&str]) -> Result<Self> {
        let mut opts = Options {
            app: "counter".to_string(),
            device: None,
        };
        for (flag, value) in parse_flags(args, &["--app", "--device"])? {
            match flag {
                "--app" => opts.app = value.to_string(),
                _ => opts.device = Some(value.to_string()),
            }
        }
        Ok(opts)
    }
}

fn require_mac() -> Result {
    if !cfg!(target_os = "macos") {
        bail!("iOS builds need a Mac with Xcode");
    }
    Ok(())
}

pub fn build(opts: &Options) -> Result<PathBuf> {
    require_mac()?;
    let (rust_target, swift_target) = if std::env::consts::ARCH == "aarch64" {
        ("aarch64-apple-ios-sim", "arm64-apple-ios15.0-simulator")
    } else {
        ("x86_64-apple-ios", "x86_64-apple-ios15.0-simulator")
    };
    exec(
        cargo()
            .args([
                "rustc",
                "-p",
                &opts.app,
                "--lib",
                "--crate-type",
                "staticlib",
            ])
            .args(["--target", rust_target]),
    )?;

    let app = root()
        .join("target")
        .join("ios")
        .join(&opts.app)
        .join("Morpho.app");
    if app.exists() {
        fs::remove_dir_all(&app)?;
    }
    fs::create_dir_all(&app)?;

    let sdk = capture(cmd("xcrun").args(["--sdk", "iphonesimulator", "--show-sdk-path"]))?;
    let static_lib = root()
        .join("target")
        .join(rust_target)
        .join("debug")
        .join(format!("lib{}.a", opts.app.replace('-', "_")));
    let mut swiftc = cmd("xcrun");
    swiftc
        .args(["swiftc", "-sdk", sdk.trim(), "-target", swift_target])
        .args(["-import-objc-header", "ios/Morpho.h", "-o"])
        .arg(app.join("MorphoDemo"))
        .arg("ios/main.swift")
        .arg(static_lib)
        .args(["-lc++", "-lz"]);
    for framework in FRAMEWORKS {
        swiftc.args(["-framework", framework]);
    }
    exec(&mut swiftc)?;

    fs::copy(
        root().join("ios").join("Info.plist"),
        app.join("Info.plist"),
    )?;
    exec(cmd("codesign").args(["--force", "--sign", "-"]).arg(&app))?;
    eprintln!("Built {}", app.display());
    Ok(app)
}

pub fn run(opts: &Options) -> Result {
    require_mac()?;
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
    exec(cmd("xcrun").args(["simctl", "launch", &device.udid, BUNDLE_ID]))?;
    eprintln!("Running on {} ({})", device.name, device.udid);
    Ok(())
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
    fn picks_the_newest_runtime_iphone() {
        let devices = parse_simulators(LIST);
        assert_eq!(newest_iphone(&devices).unwrap().name, "iPhone 16 Pro");
    }
}
