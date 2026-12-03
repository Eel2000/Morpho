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
                                   Build target/android/morpho-demo.apk
                                   (default ABI: the emulator ABI for this machine)
  android run [--app NAME] [--abi ABI]... [--avd NAME] [--serial ID]
                                   Build, install and launch on a connected device,
                                   or boot an emulator if none is connected
                                   (default ABI: the device's own)

  --app is the app's Cargo package (default: counter, in examples/counter).

iOS (macOS only):
  ios build                        Build target/ios/Morpho.app for the simulator
  ios run [--device NAME|UDID]     Build, boot a simulator if needed, install and launch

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
        ["ios", "build"] => ios::build().map(drop),
        ["ios", "run", rest @ ..] => ios::run(&ios::Options::parse(rest)?),
        [] | ["help" | "-h" | "--help"] => {
            print!("{USAGE}");
            Ok(())
        }
        _ => bail!("unknown command `{}`\n\n{USAGE}", words.join(" ")),
    }
}
