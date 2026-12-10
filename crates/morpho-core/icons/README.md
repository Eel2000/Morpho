# Icons

`src/view/symbols.rs` holds the outline paths of 50 Material Symbols (outlined style, 24 px design), from https://github.com/google/material-design-icons (`symbols/web/<name>/materialsymbolsoutlined/<name>_24px.svg`), under the Apache License 2.0: see `LICENSE-material-symbols`. To add one, copy the `d` attribute of its `<path>` into a new `Icon` variant and the match in `Icon::symbol`.
