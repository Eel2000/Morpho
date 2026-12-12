# Debugging

A Morpho app is an ordinary Rust crate. On a phone it is compiled to a native library, loaded by a small host: a Kotlin activity on Android, and on iOS a host written in Rust behind a few lines of Swift. The app is debugged with the usual Rust tools (`log`, `println!`, LLDB with Rust's pretty-printers) and can use any crate that builds for the target.

**Contents**

1. [Logs](#1-logs)
2. [LLDB in the terminal](#2-lldb-in-the-terminal)
3. [Breakpoints in Visual Studio Code](#3-breakpoints-in-visual-studio-code)
4. [Using existing crates](#4-using-existing-crates)

In the Morpho repository, replace `morpho` with `cargo xtask` in the commands below.

## 1. Logs

| The app writes | Android | iOS |
|---|---|---|
| `log::info!`, `log::warn!` and the other `log` macros | Logcat, with the record's target as the tag | The unified log, with the bundle identifier as the subsystem and the target as the category |
| `println!`, `eprintln!`, `dbg!` | Logcat, tag `stdout` | The unified log, category `stdout` |
| A panic | Logcat, tag `Morpho`, with a backtrace | The unified log, category `Morpho`, as a fault, with a backtrace |

Debug builds record `debug` messages and above, release builds `info` and above. The host installs the logger, so an app only depends on the `log` crate. A crate that logs with `tracing` reaches the same logger through `tracing`'s `log` feature.

`morpho android run` and `morpho ios run` show the app's log in the terminal until you press Ctrl-C. `--detach` returns as soon as the app has started.

- **Android:** the log is `adb logcat --pid=<pid>`, so crashes of the app appear too. Ctrl-C stops the log; the app keeps running.
- **iOS:** the log is `log stream --predicate 'subsystem == "<bundle id>"'`, while `simctl launch --console-pty` runs the app. Ctrl-C stops the app. Console.app shows the same records under the bundle identifier.

Both hosts send standard output and standard error to the system log, because neither platform keeps them when no debugger is attached. A `println!` therefore reaches Logcat or Console.app from a phone that is not connected to a terminal.

## 2. LLDB in the terminal

```bash
morpho android run --debug      # a phone or an emulator
morpho ios run --debug          # the iOS simulator
```

Both commands stop the app before Morpho builds its first view, attach LLDB with the Rust pretty-printers loaded (so that `Vec`, `String`, `Option` and `HashMap` show their contents), and give you the LLDB prompt:

```text
(lldb) breakpoint set --file lib.rs --line 42
(lldb) breakpoint set --name my_app::pages::home
(lldb) continue
(lldb) frame variable          # when a breakpoint is hit
(lldb) bt
```

**Android** needs only the NDK. `run --debug` builds the library without optimisations, copies the NDK's `lldb-server` into the app's data folder with `run-as` (debug APKs are debuggable), and sets the system property `debug.morpho.wait` to the app's package, so that the host waits for the debugger before starting. It then starts the app and connects the NDK's LLDB. Symbols come from the unstripped library in `target/android/<app>/lib/<abi>`. When LLDB exits, the property is cleared and the server stopped, so the next start does not wait.

**iOS** launches the app with `simctl launch --wait-for-debugger`, which stops it before its first instruction, and attaches `rust-lldb`: Xcode's LLDB with the Rust toolchain's pretty-printers. The default `ios run` build is unoptimised and includes debug information; `--release` builds an optimised app.

## 3. Breakpoints in Visual Studio Code

The [Morpho extension](../editors/vscode/README.md) attaches Visual Studio Code's debugger, through the CodeLLDB extension, on Android, the iOS simulator and the desktop: run **Morpho: Debug on Device**, or press F5 with a `morpho` launch configuration.

On Android and the iOS simulator, the extension runs `run --debug-server`:

1. **Preparation.** The command does what `run --debug` does, without opening LLDB: an unoptimised build, the NDK's `lldb-server` installed in the app on Android, and the app started and waiting for the debugger.
2. **Connection.** Once the app is waiting, the command prints one line, `MORPHO_DEBUG {json}`, with the app's process identifier and the LLDB commands that reach the device. On Android these are `platform select remote-android`, then `platform connect unix-abstract-connect://<serial>/<package>/lldb.sock`; the serial number in the URL lets the editor's LLDB find the device without `ANDROID_SERIAL`.
3. **Attaching.** The extension passes these commands and the process identifier to CodeLLDB's `attach` request. Breakpoints set in the editor are installed before the app resumes, so code that runs at start-up stops too.
4. **End of the session.** The command keeps `lldb-server` running until its standard input closes, which the extension does when the debug session ends. It then clears `debug.morpho.wait` and stops the server, as `run --debug` does.

The desktop preview is debugged as a local program: the extension builds it with `cargo build` and CodeLLDB launches it.

## 4. Using existing crates

Most crates work without changes. A few points are worth knowing:

- **Android APIs from Rust.** The host fills in [`ndk-context`](https://crates.io/crates/ndk-context) with the `JavaVM` and the application `Context`. Crates that call Java look for them there: `cpal` and `oboe`, `webbrowser`, `keyring`, and anything built on the `jni` crate. Your own code can use them in the same way:

  ```rust
  let ctx = ndk_context::android_context();
  let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }?;
  ```

- **iOS APIs from Rust.** Use the `objc2` crates (`objc2-foundation`, `objc2-ui-kit` and others) on the main thread.
- **TLS.** Prefer `rustls` to OpenSSL, which needs a cross-compiled C library on both platforms. `morpho-http` uses `rustls` with the platform's certificate verifier.
- **Files.** An app may only write inside its own folders. `morpho_ui::paths::data_dir()`, `cache_dir()` and `temp_dir()` return them on every platform.
- **Asynchronous code.** Morpho's executor runs the UI tasks. Tokio-based code runs on the I/O thread through `morpho_ui::io::background`, or on its own runtime; results come back to the UI through `.await` on the UI thread or a `StateSender`.
- **C dependencies** are compiled with the NDK's clang (`cargo-ndk` sets `CC`) and with Xcode's clang (the `cc` crate handles the iOS targets), provided their build scripts support cross-compilation.
