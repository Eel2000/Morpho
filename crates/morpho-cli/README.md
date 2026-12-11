# morpho-cli

The `morpho` command line tool, which creates Morpho apps and builds, installs and runs them on Android and the iOS simulator.

```bash
cargo install morpho-cli

morpho new my_app         # a new app, depending on morpho-ui from crates.io
cd my_app
cargo run                 # the desktop preview
morpho doctor             # checks the tools each platform needs
morpho android run        # builds, installs and starts the app on a phone or an emulator
morpho ios run            # the same on the iOS simulator (macOS only)
```

| Command | Effect |
|---|---|
| `morpho new NAME` | Creates an app in `./NAME`: its `Cargo.toml`, root view, screens, Android and iOS entry points, and the desktop preview |
| `morpho doctor` | Lists the tools each platform needs, found or missing, with what to install |
| `morpho preview` | Runs the app in the desktop window; `--watch` restarts it on each change, `--serve` serves its previews to Visual Studio Code |
| `morpho android build`, `run`, `release` | Builds a debug APK; builds, installs and starts the app, then shows its log; builds a release bundle with Gradle |
| `morpho ios build`, `run` | Builds the app for the simulator; builds, installs and starts it, then shows its output |

`run` accepts `--watch` to rebuild and restart the app on each change, and `--debug` to attach LLDB. Android builds work on Windows, macOS and Linux; iOS builds need a Mac with Xcode. `morpho help` lists every command and option.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps created by `morpho new` depend on [`morpho-ui`](https://crates.io/crates/morpho-ui). The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
