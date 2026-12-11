//! `morpho preview`: the app in its desktop window (`cargo run`), and with
//! `--watch` restarted on each change.

use std::process::Child;

use crate::util::{cargo, exec, parse_flags, take_switches, Result};

pub fn run(args: &[&str]) -> Result {
    let ([watch], rest) = take_switches(args, ["--watch"]);
    let mut app = crate::layout::default_app();
    for (_, value) in parse_flags(&rest, &["--app"])? {
        app = value.to_string();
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
