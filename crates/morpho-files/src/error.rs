//! What can go wrong with a file.

use std::fmt;
use std::io;

/// Why a file or a folder could not be used. The texts come from the
/// platform, for a log rather than for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FileError {
    /// The user picked a file the filter does not let through. Android's
    /// picker cannot filter by extension, so such a file can be picked
    /// there; using it gives this error.
    WrongType {
        /// The file's name.
        name: String,
        /// What the filter asked for: `image/*, .md`.
        wanted: String,
    },
    /// It is no longer there: deleted, moved, or its provider is gone.
    NotFound(String),
    /// The app may not use it, or may no longer.
    Denied(String),
    /// The folder already has a file of this name.
    Exists(String),
    /// Not a name a file can have: empty, `..`, or with a `/`.
    InvalidName(String),
    /// Anything else: no space left, no network for a file in the cloud.
    Other(String),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileError::WrongType { name, wanted } => {
                write!(f, "{name} is not of the type asked for ({wanted})")
            }
            FileError::NotFound(what) => write!(f, "not found: {what}"),
            FileError::Denied(what) => write!(f, "access denied: {what}"),
            FileError::Exists(name) => write!(f, "{name} already exists"),
            FileError::InvalidName(name) => write!(f, "{name:?} is not a file name"),
            FileError::Other(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for FileError {}

impl From<io::Error> for FileError {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::NotFound => FileError::NotFound(e.to_string()),
            io::ErrorKind::PermissionDenied => FileError::Denied(e.to_string()),
            io::ErrorKind::AlreadyExists => FileError::Exists(e.to_string()),
            _ => FileError::Other(e.to_string()),
        }
    }
}
