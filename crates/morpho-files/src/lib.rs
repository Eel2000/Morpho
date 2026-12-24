//! File and folder pickers for Morpho apps (docs/polish.md §8): the
//! system's own, which reach files the app could not read otherwise (other
//! apps' files, cloud providers, USB drives). They need no permission: the
//! user's choice is the permission.
//!
//! ```ignore
//! use morpho_files::{files, FileFilter};
//!
//! let files = files();
//! button("Attach", move || {
//!     let files = files.clone();
//!     spawn(async move {
//!         let filter = FileFilter::images().types(["application/pdf"]);
//!         // None: the user closed the picker.
//!         let Some(file) = files.pick_file(filter).await else { return };
//!         match file.read().await {
//!             Ok(bytes) => attach(file.name(), bytes),
//!             Err(e) => message.set(e.to_string()),
//!         }
//!     });
//! })
//! ```
//!
//! - [`Files::pick_file`], [`pick_files`](Files::pick_files): files to read,
//!   those a [`FileFilter`] lets through.
//! - [`Files::save_file`]: where to write a new file.
//! - [`Files::pick_folder`]: a [`PickedFolder`] to list, and to read, create
//!   and delete files in. [`keep`](PickedFolder::keep) it to
//!   [`reopen`](Files::reopen) it after a restart.
//!
//! Call the pickers on the UI thread (in a `.task`, a `spawn` or an event
//! handler). Files are read and written on `morpho-io`'s runtime. The
//! desktop preview has no pickers: there, each one is cancelled at once.

mod error;
mod filter;
mod host;
mod picked;

#[cfg(target_os = "android")]
#[path = "android.rs"]
mod platform;
#[cfg(target_os = "ios")]
#[path = "ios.rs"]
mod platform;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[path = "preview.rs"]
mod platform;

#[cfg(test)]
mod tests;

use std::fmt;
use std::sync::Arc;

use morpho_io::tokio::sync::oneshot;

pub use error::FileError;
pub use filter::FileFilter;
pub use picked::{FileReader, FolderEntry, PickedFile, PickedFolder};

use host::{Host, Item, Request};
use picked::on_io;

/// The system's file pickers. Get it with [`files`], or provide it like any
/// service (`app(root).provide(Files::new())`) and read it with
/// `use_ctx::<Files>()`. Cloning it is cheap.
#[derive(Clone)]
pub struct Files {
    host: Arc<dyn Host>,
}

impl fmt::Debug for Files {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Files").finish_non_exhaustive()
    }
}

impl Default for Files {
    fn default() -> Self {
        Self::new()
    }
}

/// The [`Files`] provided above this component, or the system's. Call it in
/// a component's body and capture it in closures and tasks.
pub fn files() -> Files {
    morpho_core::view::try_use_ctx().unwrap_or_default()
}

impl Files {
    /// The system's pickers.
    pub fn new() -> Self {
        Files {
            host: Arc::new(platform::Platform),
        }
    }

    /// Lets the user pick a file, among those `filter` lets through. `None`
    /// if they closed the picker.
    ///
    /// Android's picker cannot filter by extension: it also offers files
    /// whose type it does not know. One that does not match gives
    /// [`FileError::WrongType`] when it is used ([`PickedFile::check`]).
    pub async fn pick_file(&self, filter: FileFilter) -> Option<PickedFile> {
        self.open(filter, false).await.into_iter().next()
    }

    /// Lets the user pick any number of files: none if they closed the
    /// picker. Each is checked as in [`Files::pick_file`].
    pub async fn pick_files(&self, filter: FileFilter) -> Vec<PickedFile> {
        self.open(filter, true).await
    }

    /// Lets the user pick a folder. `None` if they closed the picker.
    ///
    /// Android 11 and later do not give out the top of the storage, nor its
    /// `Download` and `Android/data` folders; the user can make a folder.
    pub async fn pick_folder(&self) -> Option<PickedFolder> {
        let item = self.pick(Request::Folder).await.into_iter().next()?;
        let host = self.host.clone();
        let folder = on_io(move || PickedFolder::picked(host, item)).await;
        folder
            .inspect_err(|e| log::warn!("morpho-files: the picked folder: {e}"))
            .ok()
    }

    /// Lets the user choose where a new file goes, `name` suggested:
    /// [`write`](PickedFile::write) to what it returns. `None` if they
    /// closed the picker.
    ///
    /// The file exists, empty, from the moment the user confirms. `filter`
    /// says what kind of file it is when `name` has no extension.
    pub async fn save_file(&self, name: &str, filter: FileFilter) -> Option<PickedFile> {
        let name = suggested_name(name, &filter);
        let picked = self.pick(Request::Save { name, filter }).await;
        let item = picked.into_iter().next()?;
        let host = self.host.clone();
        Some(on_io(move || PickedFile::picked(host, item, None)).await)
    }

    /// The folder that [`PickedFolder::keep`] gave `kept` for, after a
    /// restart. `None` if it was deleted, or if the user or the system
    /// withdrew the app's access: ask for it again with
    /// [`Files::pick_folder`].
    pub async fn reopen(&self, kept: &str) -> Option<PickedFolder> {
        let (host, kept) = (self.host.clone(), kept.to_string());
        let folder = on_io(move || match host.reopen(&kept)? {
            Some(item) => PickedFolder::picked(host, item).map(Some),
            None => Ok(None),
        })
        .await;
        folder.unwrap_or_else(|e| {
            log::warn!("morpho-files: reopening a folder: {e}");
            None
        })
    }

    async fn open(&self, filter: FileFilter, multiple: bool) -> Vec<PickedFile> {
        let request = Request::Open {
            filter: filter.clone(),
            multiple,
        };
        let items = self.pick(request).await;
        if items.is_empty() {
            return Vec::new();
        }
        let host = self.host.clone();
        // Names and sizes come from each file's provider, which may be slow.
        on_io(move || {
            let filter = (!host.filters_exactly()).then_some(&filter);
            let file = |item| PickedFile::picked(host.clone(), item, filter);
            items.into_iter().map(file).collect()
        })
        .await
    }

    /// Shows a picker and waits for the user. A picker that cannot be shown
    /// is logged, and counts as closed.
    async fn pick(&self, request: Request) -> Vec<Item> {
        let (answer, picked) = oneshot::channel();
        self.host.pick(request, answer);
        match picked.await {
            Ok(Ok(items)) => items,
            Ok(Err(e)) => {
                log::warn!("morpho-files: no picker: {e}");
                Vec::new()
            }
            Err(_) => Vec::new(),
        }
    }
}

/// A name the save picker can suggest: no path in it, and an extension if
/// the filter names one.
fn suggested_name(name: &str, filter: &FileFilter) -> String {
    let clean = |c: char| {
        if c.is_control() || matches!(c, '/' | '\\' | ':') {
            '-'
        } else {
            c
        }
    };
    // A leading dot would hide the file.
    let name: String = name
        .trim()
        .trim_start_matches('.')
        .chars()
        .map(clean)
        .collect();
    let name = if name.is_empty() { "file".into() } else { name };
    match filter.wanted_extensions().first() {
        Some(wanted) if filter::extension(&name).is_none() => format!("{name}.{wanted}"),
        _ => name,
    }
}
