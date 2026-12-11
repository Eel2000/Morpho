//! `morpho doctor`: what each platform needs, found or missing, and what to
//! install. Changes nothing.

use crate::android;
use crate::util::{bare_cargo, which, Result};

pub fn run() -> Result {
    let mut missing = 0;
    let mut report = |section: &str, checks: Vec<(String, std::result::Result<String, String>)>| {
        println!("{section}");
        for (name, result) in checks {
            match result {
                Ok(found) => println!("  [ok] {name}: {found}"),
                Err(why) => {
                    missing += 1;
                    println!("  [--] {name}: {why}");
                }
            }
        }
        println!();
    };

    report("Rust", rust_checks());
    report("Android", android::doctor_checks());
    if cfg!(target_os = "macos") {
        report("iOS", ios_checks());
    } else {
        println!("iOS\n  iOS apps build on a Mac with Xcode.\n");
    }
    if missing == 0 {
        println!("Everything is in place.");
    } else {
        println!("{missing} thing(s) missing: install them for the platform you need.");
    }
    Ok(())
}

type Check = (String, std::result::Result<String, String>);

fn rust_checks() -> Vec<Check> {
    let version = bare_cargo()
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .ok_or_else(|| "cargo not found: install Rust from https://rustup.rs".to_string());
    let installed = std::process::Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let mut checks = vec![("cargo".to_string(), version)];
    let mut targets = vec!["aarch64-linux-android", "x86_64-linux-android"];
    if cfg!(target_os = "macos") {
        targets.extend(["aarch64-apple-ios-sim", "x86_64-apple-ios"]);
    }
    for target in targets {
        let found = match &installed {
            Some(list) if list.lines().any(|l| l.trim() == target) => Ok("installed".to_string()),
            Some(_) => Err(format!("missing: rustup target add {target}")),
            None => Err("rustup not found: targets cannot be checked".to_string()),
        };
        checks.push((format!("target {target}"), found));
    }
    checks
}

fn ios_checks() -> Vec<Check> {
    let xcode = std::process::Command::new("xcode-select")
        .arg("-p")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .ok_or_else(|| "Xcode not found: install it from the App Store".to_string());
    let xcrun = which("xcrun")
        .map(|p| p.display().to_string())
        .ok_or_else(|| "xcrun not found: install Xcode's command line tools".to_string());
    vec![("Xcode".to_string(), xcode), ("xcrun".to_string(), xcrun)]
}
