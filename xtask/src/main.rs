//! Build and run the Morpho demo apps: `cargo xtask <command>`.
//!
//! Works the same on Windows, macOS and Linux (iOS commands need a Mac).

mod android;
mod ios;
mod util;

use util::Result;

const USAGE: &str = "\
Usage: cargo xtask <command>

Android:
  android build [--app NAME] [--abi ABI]...
                                   Build a debug APK into target/android/<app>
                                   (default ABI: the emulator ABI for this machine)
  android run [--app NAME] [--abi ABI]... [--avd NAME] [--serial ID] [--full]
              [--debug] [--detach]
                                   Build, install and launch on a connected device,
                                   or boot an emulator if none is connected
                                   (default ABI: the device's own). When only Rust
                                   changed, pushes the new library and restarts the
                                   app instead of reinstalling; --full reinstalls.
                                   Then shows the app's log until Ctrl-C (--detach
                                   returns at once). --debug builds without
                                   optimisations and attaches the NDK's LLDB.
  android release [--app NAME] [--abi ABI]...
                                   Build a release bundle (.aab) with Gradle

  --app is the app's Cargo package (default: counter).
  build and run skip Gradle: cargo-ndk, kotlinc (once, cached) and the SDK tools
  make the APK. They use the app's Gradle project, examples/<app>/android, only
  when it adds Android dependencies, sources or resources. Android Studio can
  open and run that project directly.

iOS (macOS only):
  ios build [--app NAME] [--release]
                                   Build target/ios/<app>/<app>.app for the simulator
  ios run [--app NAME] [--release] [--device NAME|UDID] [--debug] [--detach]
                                   Build, boot a simulator if needed, install and launch,
                                   then show the app's output until it exits or Ctrl-C
                                   (--detach returns at once). --debug attaches rust-lldb
                                   before the app's first instruction.
                                   examples/<app>/ios/ may hold the app's own
                                   Info.plist and Assets.xcassets.

ABIs: arm64-v8a, armeabi-v7a, x86_64, x86
";

fn main() {
    if let Err(e) = try_main() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn try_main() -> Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["android", "build", rest @ ..] => android::build(&android::Options::parse(rest)?),
        ["android", "run", rest @ ..] => android::run(&android::Options::parse(rest)?),
        ["android", "release", rest @ ..] => android::release(&android::Options::parse(rest)?),
        ["ios", "build", rest @ ..] => ios::build(&ios::Options::parse(rest)?).map(drop),
        ["ios", "run", rest @ ..] => ios::run(&ios::Options::parse(rest)?),
        [] | ["help" | "-h" | "--help"] => {
            print!("{USAGE}");
            Ok(())
        }
        _ => bail!("unknown command `{}`\n\n{USAGE}", words.join(" ")),
    }
}
