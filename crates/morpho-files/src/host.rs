//! What this crate asks of the platform: a picker shown over the app, and
//! the files behind what the user picked. Android and iOS implement
//! [`Host`]; the tests have one of their own.

use std::any::Any;
use std::fmt;
use std::io::Read;
use std::sync::Arc;

use morpho_io::tokio::sync::oneshot;

use crate::{FileError, FileFilter};

/// Which picker to show.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(any(target_os = "android", target_os = "ios", test)),
    allow(dead_code)
)]
pub(crate) enum Request {
    /// Files to read.
    Open {
        /// Which files it offers.
        filter: FileFilter,
        /// Whether the user can choose several.
        multiple: bool,
    },
    /// A folder.
    Folder,
    /// Where to save a new file.
    Save {
        /// The name it suggests.
        name: String,
        /// The kind of file, when the name has no extension.
        filter: FileFilter,
    },
}

/// Where the platform sends what the user chose: nothing when they
/// cancelled. Dropping it counts as a cancel.
pub(crate) type Answer = oneshot::Sender<Result<Vec<Item>, FileError>>;

/// A file or a folder the platform gave access to.
#[derive(Clone)]
pub(crate) struct Item {
    /// Where it is: a `content://` URI on Android, a path on iOS.
    pub location: String,
    /// What keeps it readable (iOS's security scope), let go with the
    /// last item that needs it.
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    pub access: Option<Arc<dyn Any + Send + Sync>>,
}

impl fmt::Debug for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.location)
    }
}

/// What the platform says about an item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Info {
    pub name: String,
    /// `None` when the provider does not know it.
    pub size: Option<u64>,
    pub mime_type: Option<String>,
    /// The extension that goes with `mime_type`.
    pub type_extension: Option<String>,
    pub folder: bool,
}

/// The platform. [`Host::pick`] is called on the UI thread; everything else
/// off it, and may take its time (a file in the cloud is downloaded first).
pub(crate) trait Host: Send + Sync + 'static {
    /// Shows a picker, and answers when the user has chosen.
    fn pick(&self, request: Request, answer: Answer);

    /// Whether the picker offers only files the filter lets through. If
    /// not, what the user picked is checked again.
    fn filters_exactly(&self) -> bool;

    fn describe(&self, item: &Item) -> Result<Info, FileError>;

    /// Opens a file for reading, from its start.
    fn open(&self, item: &Item) -> Result<Box<dyn Read + Send>, FileError>;

    /// Replaces a file's contents.
    fn write(&self, item: &Item, bytes: &[u8]) -> Result<(), FileError>;

    /// The files and folders directly inside `folder`.
    fn list(&self, folder: &Item) -> Result<Vec<(Item, Info)>, FileError>;

    /// Creates an empty file in `folder`: [`FileError::Exists`] if `name`
    /// is taken.
    fn create(&self, folder: &Item, name: &str) -> Result<(Item, Info), FileError>;

    fn delete(&self, item: &Item) -> Result<(), FileError>;

    /// Asks the system to remember that the app may use `folder`, as a
    /// string for [`Host::reopen`].
    fn keep(&self, folder: &Item) -> Result<String, FileError>;

    /// The folder kept as `kept`, or `None` if it is gone or the app may
    /// no longer use it.
    fn reopen(&self, kept: &str) -> Result<Option<Item>, FileError>;
}
