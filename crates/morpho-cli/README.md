# morpho-cli

The `morpho` command for [Morpho](https://github.com/Eel2000/Morpho) apps, a Rust UI framework for Android and iOS.

```bash
cargo install morpho-cli

morpho new my_app         # an app taking morpho-ui from crates.io
cd my_app
cargo run                 # the desktop preview
morpho android run        # a phone or an emulator
morpho ios run            # the iOS simulator (macOS)
morpho doctor             # what each platform still needs
```

`morpho help` lists every option. Early alpha: the commands may change between releases.
