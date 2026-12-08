//! `cargo xtask android run --debug`: LLDB attached to the app, with Rust's
//! pretty-printers, using only the NDK's tools (docs/debugging.md).
//!
//! 1. The NDK's `lldb-server` is copied into the app's data directory with
//!    `run-as` (debuggable apps only) and started as a platform server on an
//!    abstract socket.
//! 2. `debug.morpho.wait` is set to the package, so the Rust host waits in
//!    `nativeCreate` until a debugger attaches; breakpoints in startup code hit.
//! 3. The app starts; the NDK's LLDB connects to the server, attaches, and
//!    loads the pretty-printers from the Rust toolchain. Symbols come from the
//!    unstripped local library.

use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};

use super::{Device, Sdk};
use crate::bail;
use crate::util::{capture, cmd, exec, Result};

/// The system property the host reads (`morpho_android` `debug` module).
const WAIT_PROPERTY: &str = "debug.morpho.wait";

pub fn run(sdk: &Sdk, device: &Device, lib: &Path, abi: &str) -> Result {
    let ndk = sdk.ndk()?;
    let prebuilt = ndk_prebuilt(&ndk)?;
    let server = lldb_server(&prebuilt, abi)?;
    let lldb = prebuilt
        .join("bin")
        .join(if cfg!(windows) { "lldb.cmd" } else { "lldb.sh" });
    if !lldb.is_file() {
        bail!("{} not found (NDK too old?)", lldb.display());
    }

    let package = device.package;
    let socket = format!("/{package}/lldb.sock");
    install_server(device, &server)?;
    let mut server = start_server(device, &socket)?;

    let result = (|| {
        exec(device.shell().args(["setprop", WAIT_PROPERTY, package]))?;
        device.start()?;
        let pid = device.pid()?;
        eprintln!("{package} (pid {pid}) is waiting for the debugger. In LLDB: set breakpoints, then `continue`.");

        let sysroot = capture(cmd("rustc").args(["--print", "sysroot"]))?;
        let printers = Path::new(sysroot.trim()).join("lib/rustlib/etc/lldb_lookup.py");
        let lib_dir = lib.parent().ok_or("bad library path")?;
        let mut lldb_cmd = cmd(&lldb);
        lldb_cmd.env("ANDROID_SERIAL", device.serial);
        if printers.is_file() {
            lldb_cmd
                .arg("--one-line-before-file")
                .arg(format!("command script import \"{}\"", printers.display()));
        }
        lldb_cmd.args(
            lldb_commands(&socket, lib_dir, &pid)
                .iter()
                .flat_map(|c| ["-o", c.as_str()]),
        );
        eprintln!("> {}", lldb.display());
        lldb_cmd.status()?;
        Ok(())
    })();

    // Leave nothing behind: the next normal start must not wait.
    device
        .shell()
        .args(["setprop", WAIT_PROPERTY, "''"])
        .status()
        .ok();
    server.kill().ok();
    device
        .shell()
        .arg(format!("run-as {package} pkill -f lldb-server"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok();
    result
}

/// What LLDB runs before handing over the prompt.
fn lldb_commands(socket: &str, lib_dir: &Path, pid: &str) -> Vec<String> {
    vec![
        "platform select remote-android".into(),
        format!("platform connect unix-abstract-connect://{socket}"),
        // Use the unstripped library from the build instead of downloading it.
        format!(
            "settings append target.exec-search-paths \"{}\"",
            lib_dir.display()
        ),
        format!("process attach --pid {pid}"),
    ]
}

/// `toolchains/llvm/prebuilt/<host>` in the NDK.
fn ndk_prebuilt(ndk: &Path) -> Result<PathBuf> {
    let dir = ndk.join("toolchains/llvm/prebuilt");
    std::fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| p.join("bin").is_dir())
        .ok_or_else(|| format!("no prebuilt toolchain in {}", dir.display()).into())
}

/// The NDK's `lldb-server` for the device's ABI.
fn lldb_server(prebuilt: &Path, abi: &str) -> Result<PathBuf> {
    let arch = match abi {
        "arm64-v8a" => "aarch64",
        "armeabi-v7a" => "arm",
        "x86_64" => "x86_64",
        "x86" => "i386",
        other => bail!("no lldb-server for ABI {other}"),
    };
    let clang = prebuilt.join("lib/clang");
    for version in std::fs::read_dir(&clang)?.filter_map(|e| e.ok()) {
        let server = version
            .path()
            .join("lib/linux")
            .join(arch)
            .join("lldb-server");
        if server.is_file() {
            return Ok(server);
        }
    }
    bail!("lldb-server for {arch} not found under {}", clang.display())
}

/// Copies `lldb-server` into the app's data directory, where `run-as` can run it.
fn install_server(device: &Device, server: &Path) -> Result {
    let tmp = "/data/local/tmp/morpho-lldb-server";
    exec(
        cmd(device.adb)
            .args(["-s", device.serial, "push", "-q"])
            .arg(server)
            .arg(tmp),
    )?;
    let out = capture(device.shell().arg(format!(
        "run-as {} sh -c 'cp {tmp} ./lldb-server && chmod 700 ./lldb-server' && echo copied",
        device.package
    )))?;
    if !out.contains("copied") {
        bail!(
            "run-as could not install lldb-server (is the app debuggable?): {}",
            out.trim()
        );
    }
    Ok(())
}

/// Starts the platform server in the background; it lives until killed.
fn start_server(device: &Device, socket: &str) -> Result<Child> {
    // An earlier session's server would hold the socket.
    device
        .shell()
        .arg(format!("run-as {} pkill -f lldb-server", device.package))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok();
    let child = device
        .shell()
        .arg(format!(
            "run-as {} ./lldb-server platform --server --listen unix-abstract://{socket}",
            device.package
        ))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Give it a moment to listen before LLDB connects.
    std::thread::sleep(std::time::Duration::from_millis(500));
    Ok(child)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lldb_connects_then_attaches() {
        let c = lldb_commands(
            "/dev.morpho.counter/lldb.sock",
            Path::new("/t/lib/x86_64"),
            "42",
        );
        assert_eq!(c[0], "platform select remote-android");
        assert_eq!(
            c[1],
            "platform connect unix-abstract-connect:///dev.morpho.counter/lldb.sock"
        );
        assert!(c[2].contains("/t/lib/x86_64"));
        assert_eq!(c[3], "process attach --pid 42");
    }
}
