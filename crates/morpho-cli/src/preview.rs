//! `morpho preview`: the app in its desktop window (`cargo run`), and with
//! `--watch` restarted on each change. `--serve` runs the preview server the
//! VS Code extension talks to (docs/preview.md).

use std::process::Child;

use crate::util::{cargo, exec, parse_flags, take_switches, Result};

pub fn run(args: &[&str]) -> Result {
    let ([watch, serve], rest) = take_switches(args, ["--watch", "--serve"]);
    let mut app = crate::layout::default_app();
    for (_, value) in parse_flags(&rest, &["--app"])? {
        app = value.to_string();
    }
    if serve {
        return exec(&mut serve_command(&app));
    }
    if !watch {
        return exec(cargo().args(["run", "-p", &app]));
    }
    let mut window: Option<Child> = None;
    crate::watch::run(&app, || {
        // Stopped first: Windows cannot replace a running program.
        if let Some(mut old) = window.take() {
            old.kill().ok();
            old.wait().ok();
        }
        // A compile error is shown by cargo; the next change tries again.
        window = Some(cargo().args(["run", "-p", &app]).spawn()?);
        Ok(())
    })
}

/// `cargo run` of the app with `MORPHO_PREVIEW=serve`: its desktop binary
/// prints `MORPHO_PREVIEW_PORT <port> <token>` and serves its previews.
///
/// The app crate is built as one codegen unit: `#[preview]` registers each
/// preview in a static the binary never names, and a linker keeps only the
/// object files of a library that something uses. In one object, the
/// previews come with the app's root view.
fn serve_command(app: &str) -> std::process::Command {
    let mut c = cargo();
    c.args(["run", "-p", app, "--config"])
        .arg(format!("profile.dev.package.\"{app}\".codegen-units=1"))
        .arg("--config")
        .arg(format!("profile.dev.package.\"{app}\".incremental=false"))
        .env("MORPHO_PREVIEW", "serve");
    c
}
