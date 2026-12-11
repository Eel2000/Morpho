//! Morpho's command line tool: create an app (`morpho new`), check the
//! tools (`morpho doctor`), and build and run it on Android and iOS
//! (`morpho android run`, `morpho ios run`), restarting it on each change
//! with `--watch`. The Morpho repository runs the same code as
//! `cargo xtask`.
//!
//! Works the same on Windows, macOS and Linux (iOS commands need a Mac).

mod android;
mod debug_server;
mod device;
mod doctor;
mod ios;
mod layout;
mod new;
mod preview;
mod util;
mod watch;

use util::Result;

const USAGE: &str = "\
Usage: {prog} <command>

Project:
  new NAME [--path DIR]            Create a Morpho app in ./NAME (or DIR): Cargo.toml
                                   taking morpho-ui from crates.io, the app's root view,
                                   its Android and iOS entry points and the desktop
                                   preview (cargo run)
  doctor                           Check the tools each platform needs, and say what
                                   to install
  preview [--app NAME] [--watch] [--serve]
                                   Run the app in its desktop window (cargo run);
                                   --watch restarts it on each change; --serve
                                   serves its #[preview]s to the VS Code extension


Android:
  android build [--app NAME] [--abi ABI]...
                                   Build a debug APK into target/android/<app>
                                   (default ABI: the emulator ABI for this machine)
  android run [--app NAME] [--abi ABI]... [--avd NAME] [--serial ID] [--full]
              [--debug] [--debug-server] [--detach] [--watch]
                                   Build, install and launch on a connected device,
                                   or boot an emulator if none is connected
                                   (default ABI: the device's own). When only Rust
                                   changed, pushes the new library and restarts the
                                   app instead of reinstalling; --full reinstalls.
                                   Then shows the app's log until Ctrl-C (--detach
                                   returns at once). --debug builds without
                                   optimisations and attaches the NDK's LLDB.
                                   --debug-server does the same for an editor's
                                   debugger: it prints how to attach (a
                                   MORPHO_DEBUG line) instead of opening LLDB.
                                   --watch rebuilds and restarts the app on each
                                   change to its sources (a hot restart: the app
                                   starts again from its first screen).
  android release [--app NAME] [--abi ABI]...
                                   Build a release bundle (.aab) with Gradle

  --app is the app's Cargo package (default: the package in this folder; in the
  Morpho repository, counter).
  build and run skip Gradle: cargo-ndk, kotlinc (once, cached) and the SDK tools
  make the APK. They use the app's Gradle project, examples/<app>/android, only
  when it adds Android dependencies, sources or resources. Android Studio can
  open and run that project directly.

iOS (macOS only):
  ios build [--app NAME] [--release]
                                   Build target/ios/<app>/<app>.app for the simulator
  ios run [--app NAME] [--release] [--device NAME|UDID] [--debug] [--detach]
          [--debug-server] [--watch]
                                   Build, boot a simulator if needed, install and launch,
                                   then show the app's output until it exits or Ctrl-C
                                   (--detach returns at once). --debug attaches rust-lldb
                                   before the app's first instruction;
                                   --debug-server prints how to attach instead.
                                   --watch
                                   rebuilds, reinstalls and relaunches on each
                                   change.
                                   examples/<app>/ios/ may hold the app's own
                                   Info.plist and Assets.xcassets.

ABIs: arm64-v8a, armeabi-v7a, x86_64, x86
";

/// Runs a command line (`args` without the program name) and exits on an
/// error. `program` is how the help names the tool (`morpho`,
/// `cargo xtask`); `default_app` is the app `--app` defaults to (`None`:
/// the package of the current folder).
pub fn main_with(program: &str, args: Vec<String>, default_app: Option<&str>) {
    if let Err(e) = run(program, &args, default_app) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run(program: &str, args: &[String], default_app: Option<&str>) -> Result {
    let usage = USAGE.replace("{prog}", program);
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if matches!(words.first(), Some(&("android" | "ios" | "preview"))) {
        match default_app {
            Some(app) => layout::set_default_app(app),
            None => {
                if let Some(current) = &layout::get().current {
                    layout::set_default_app(current);
                } else if !words.contains(&"--app") {
                    bail!(
                        "no app here: run this in an app's folder (one made by `morpho new`), \
                         or name it with --app"
                    );
                }
            }
        }
    }
    match words.as_slice() {
        ["new", rest @ ..] => new::run(rest),
        ["doctor"] => doctor::run(),
        ["preview", rest @ ..] => preview::run(rest),
        ["android", "build", rest @ ..] => android::build(&android::Options::parse(rest)?),
        ["android", "run", rest @ ..] => android::run(&android::Options::parse(rest)?),
        ["android", "release", rest @ ..] => android::release(&android::Options::parse(rest)?),
        ["ios", "build", rest @ ..] => ios::build(&ios::Options::parse(rest)?).map(drop),
        ["ios", "run", rest @ ..] => ios::run(&ios::Options::parse(rest)?),
        [] | ["help" | "-h" | "--help"] => {
            print!("{usage}");
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("{program} {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => bail!("unknown command `{}`\n\n{usage}", words.join(" ")),
    }
}
