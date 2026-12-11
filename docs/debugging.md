# Debugging and using crates on Android and iOS

A Morpho app is a plain Rust crate. On a phone it compiles to a native library
that a thin host (Kotlin on Android, Swift on iOS) loads, so it can use any crate
that builds for the target and is debugged with the usual Rust tools: `log`,
`println!`, LLDB with Rust's pretty-printers.

## Logs

| You write | Android | iOS |
|---|---|---|
| `log::info!`, `log::warn!`, … | Logcat, tagged with the record's target | unified log, subsystem = bundle ID, category = target |
| `println!`, `eprintln!`, `dbg!` | Logcat, tag `stdout` | unified log, category `stdout` |
| a panic | Logcat, tag `Morpho`, with a backtrace | unified log, category `Morpho` (fault), with a backtrace |

Debug builds show `debug` and above, release builds `info` and above. The host
installs the logger, so an app only depends on `log`. A crate that logs with
`tracing` reaches it through `tracing`'s `log` feature.

`cargo xtask android run` and `cargo xtask ios run` show all of it in the
terminal, like `cargo run`, until Ctrl-C (`--detach` returns at once).

- Android: `adb logcat --pid=<pid>`, so the app's crashes show too. Ctrl-C stops
  the log; the app keeps running.
- iOS: `log stream --predicate 'subsystem == "<bundle id>"'` while
  `simctl launch --console-pty` runs the app. Ctrl-C stops the app.
  Console.app shows the same records under the bundle ID, also from a device.

Both hosts pipe stdout and stderr into the system log because neither
platform keeps them outside a debugger: the same `println!` reaches Logcat or
Console.app from a phone with no terminal attached.

## LLDB

```bash
cargo xtask android run --debug     # device or emulator
cargo xtask ios run --debug         # simulator
```

Both stop the app before Morpho builds the first view, attach LLDB with the
Rust pretty-printers loaded (`Vec`, `String`, `Option`, `HashMap` display as
values), and hand you the prompt:

```text
(lldb) breakpoint set --file lib.rs --line 42
(lldb) breakpoint set --name counter::click_label
(lldb) continue
(lldb) frame variable          # when a breakpoint hits
(lldb) bt
```

**Android** uses only the NDK: `run --debug` builds the library without
optimisations, copies the NDK's `lldb-server` into the app's data directory
with `run-as` (debug APKs are debuggable), sets the system property
`debug.morpho.wait` to the package so `nativeCreate` waits for the debugger,
starts the app and connects the NDK's LLDB. Symbols come from the unstripped
library in `target/android/<app>/lib/<abi>`. When LLDB exits the property is
cleared and the server stopped, so the next start does not wait.

**iOS** launches the app with `simctl launch --wait-for-debugger`, which stops
it before its first instruction, and attaches `rust-lldb` (Xcode's LLDB plus
the toolchain's pretty-printers). The default `ios run` build is unoptimised
with debug info; `--release` is optimised.

### In VS Code, with breakpoints in the editor

The [Morpho extension](../editors/vscode/README.md) attaches VS Code's debugger through CodeLLDB on all three targets: **Morpho: Debug on Device** (or F5 with a `morpho` launch configuration).

On Android and the iOS simulator it runs `run --debug-server`:

1. **Preparation.** It does what `run --debug` does, without opening LLDB:
   - an unoptimised build;
   - on Android, the NDK's `lldb-server` in the app;
   - the app started, waiting for the debugger.
2. **Connection line.** Once the app waits, it prints one line, `MORPHO_DEBUG {json}`:
   - the pid;
   - the LLDB commands that reach the device. On Android these are `platform select remote-android`, then `platform connect unix-abstract-connect://<serial>/<package>/lldb.sock`; the serial in the URL lets an editor's LLDB find the device without `ANDROID_SERIAL`.
3. **Attaching.** The extension gives those commands and the pid to CodeLLDB's `attach`. Breakpoints set in the editor are in place before the app resumes, so startup code stops too.
4. **Ending.** The command keeps `lldb-server` running until its standard input closes: the extension closes it when the debug session ends. It then clears `debug.morpho.wait` and stops the server, as `run --debug` does.

The desktop window is debugged as a local program (`cargo build`, then CodeLLDB launches it).

## Using existing crates

Most crates work unchanged. What to know:

- **Android APIs from Rust.** The host fills in
  [`ndk-context`](https://crates.io/crates/ndk-context) with the `JavaVM` and
  the application `Context`, where crates that call Java look for them
  (`cpal`/`oboe`, `webbrowser`, `keyring`, anything built on the `jni` crate).
  Your own code can do the same:

  ```rust
  let ctx = ndk_context::android_context();
  let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }?;
  ```

- **iOS APIs from Rust:** the `objc2-*` crates (`objc2-foundation`,
  `objc2-ui-kit`, …) on the main thread.
- **TLS:** prefer `rustls` (`reqwest` with `rustls-tls`) to OpenSSL, which needs a
  cross-compiled C library on both platforms.
- **Files:** the app may only write inside its own directories. On Android,
  `Context.getFilesDir()` through `jni`; on iOS, `NSHomeDirectory()/Documents`
  or `Library` through `objc2-foundation`. (A Morpho API for these is planned.)
- **Async:** Morpho's executor runs UI tasks; `tokio` runs on its own threads as
  usual, and results come back to the UI through a `StateSender`.
- **C dependencies** build with the NDK's clang (cargo-ndk sets `CC`) and Xcode's
  clang (`cc` handles iOS targets), as long as their build scripts support
  cross-compiling.
