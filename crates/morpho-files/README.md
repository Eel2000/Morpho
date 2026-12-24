# morpho-files

The system's file and folder pickers for Morpho apps on Android and iOS. They reach files the app could not read otherwise, such as other apps' documents and cloud storage, and need no permission.

```rust
use morpho_files::{files, FileFilter};

let files = files(); // in a component's body
button("Attach", move || {
    let files = files.clone();
    spawn(async move {
        let filter = FileFilter::images().types(["application/pdf"]);
        // None: the user closed the picker.
        let Some(file) = files.pick_file(filter).await else { return };
        match file.read().await {
            Ok(bytes) => attach(file.name(), bytes),
            Err(e) => message.set(e.to_string()),
        }
    });
})
```

- `pick_file` and `pick_files` open files, those a `FileFilter` lets through: by MIME type, by extension, or both.
- `save_file` lets the user choose where a new file goes; `write` to what it returns.
- `pick_folder` gives a folder to list, and to read, create and delete files in. `keep()` returns a string to store, and `reopen` turns it back into the folder after a restart.

```rust
let Some(folder) = files.pick_folder().await else { return Ok(()) };
store(folder.keep().await?);

let note = folder.create("note.md").await?;
note.write("# Trip\n").await?;

// The next time the app starts:
let folder = files.reopen(&stored).await; // None if access was withdrawn
```

Android's picker cannot filter by extension: it also offers files whose type it does not know. If the user picks one that does not match, using it gives `FileError::WrongType`.

Show the pickers from the UI thread (a `.task`, a `spawn` or an event handler). Files are read and written on `morpho-io`'s runtime, off the UI thread. The desktop preview has no pickers: there, each one is closed at once.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps use this crate through the `files` feature of [`morpho-ui`](https://crates.io/crates/morpho-ui). The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
