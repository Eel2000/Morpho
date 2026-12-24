//! What the user picked: files to read and write, folders to work in.

use std::fmt;
use std::io::Read;
use std::sync::Arc;

use morpho_io::{background, tokio};

use crate::host::{Host, Info, Item};
use crate::{FileError, FileFilter};

/// How much [`FileReader::next`] reads at a time.
const PIECE: usize = 64 * 1024;

/// Runs `work`, which blocks, on the I/O runtime and gives its result back
/// on the UI thread. It gets a thread of its own there: waiting for a file
/// in the cloud holds up no request on the I/O thread.
pub(crate) async fn on_io<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let done = background(async { tokio::task::spawn_blocking(work).await }).await;
    done.unwrap_or_else(|e| std::panic::resume_unwind(e.into_panic()))
}

/// A file the user picked, one in a [`PickedFolder`], or a new one from
/// [`Files::save_file`](crate::Files::save_file).
///
/// The app may use it while it runs, not after a restart: copy what must
/// last to the app's own folder, or have the user pick a folder and
/// [keep](PickedFolder::keep) it. Its methods read and write off the UI
/// thread; await them in a `.task` or `spawn`.
#[derive(Clone)]
pub struct PickedFile {
    host: Arc<dyn Host>,
    item: Item,
    info: Info,
    /// The folder it was listed in, as that folder's location.
    folder: Option<String>,
    /// Why it cannot be used, known since it was picked.
    refused: Option<FileError>,
}

impl fmt::Debug for PickedFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PickedFile")
            .field("name", &self.info.name)
            .field("size", &self.info.size)
            .field("mime_type", &self.info.mime_type)
            .finish_non_exhaustive()
    }
}

/// The same file (its contents may have changed in between).
impl PartialEq for PickedFile {
    fn eq(&self, other: &Self) -> bool {
        self.item.location == other.item.location
    }
}

impl Eq for PickedFile {}

impl PickedFile {
    /// The file behind `item`, checked against `filter` if there is one. An
    /// item the platform cannot describe is still a file the user picked:
    /// using it gives the reason.
    pub(crate) fn picked(host: Arc<dyn Host>, item: Item, filter: Option<&FileFilter>) -> Self {
        let (info, refused) = match host.describe(&item) {
            Ok(info) => {
                let accepted = filter.is_none_or(|f| {
                    f.accepts(
                        &info.name,
                        info.mime_type.as_deref(),
                        info.type_extension.as_deref(),
                    )
                });
                let refused = (!accepted).then(|| FileError::WrongType {
                    name: info.name.clone(),
                    wanted: filter.map(FileFilter::to_string).unwrap_or_default(),
                });
                (info, refused)
            }
            Err(e) => (Info::default(), Some(e)),
        };
        PickedFile {
            host,
            item,
            info,
            folder: None,
            refused,
        }
    }

    /// Its name, with the extension if it has one: `report.pdf`.
    pub fn name(&self) -> &str {
        &self.info.name
    }

    /// Its size in bytes when it was picked, if its provider knows it (some
    /// cloud providers do not before downloading it).
    pub fn size(&self) -> Option<u64> {
        self.info.size
    }

    /// Its MIME type, such as `image/png`, if the system knows it.
    pub fn mime_type(&self) -> Option<&str> {
        self.info.mime_type.as_deref()
    }

    /// Whether the file can be used: [`FileError::WrongType`] if the user
    /// picked one the filter does not let through (Android's picker cannot
    /// filter by extension). Reading or writing it gives the same error, so
    /// call this only to know sooner.
    pub fn check(&self) -> Result<(), FileError> {
        self.refused.clone().map_or(Ok(()), Err)
    }

    /// Its contents. [`PickedFile::open`] reads a large file in pieces.
    pub async fn read(&self) -> Result<Vec<u8>, FileError> {
        self.check()?;
        let (host, item) = (self.host.clone(), self.item.clone());
        on_io(move || {
            let mut bytes = Vec::new();
            host.open(&item)?.read_to_end(&mut bytes)?;
            Ok(bytes)
        })
        .await
    }

    /// Opens it to read its contents piece by piece.
    pub async fn open(&self) -> Result<FileReader, FileError> {
        self.check()?;
        let (host, item) = (self.host.clone(), self.item.clone());
        let source = on_io(move || host.open(&item)).await?;
        Ok(FileReader {
            source: Source::Open(source),
        })
    }

    /// Replaces its contents. For a file from
    /// [`save_file`](crate::Files::save_file) or a folder; one the user
    /// picked to read may refuse with [`FileError::Denied`].
    ///
    /// A write that has started goes on if the future is dropped, so a
    /// screen that closes leaves no half-written file.
    pub async fn write(&self, bytes: impl Into<Vec<u8>>) -> Result<(), FileError> {
        self.check()?;
        let (host, item, bytes) = (self.host.clone(), self.item.clone(), bytes.into());
        on_io(move || host.write(&item, &bytes)).await
    }
}

enum Source {
    Open(Box<dyn Read + Send>),
    Ended,
    /// A read failed, or was dropped half-way.
    Lost,
}

/// Reads a [`PickedFile`] piece by piece, each on the I/O runtime:
///
/// ```ignore
/// let mut reader = file.open().await?;
/// while let Some(piece) = reader.next().await? {
///     hash.update(&piece);
/// }
/// ```
pub struct FileReader {
    source: Source,
}

impl fmt::Debug for FileReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileReader").finish_non_exhaustive()
    }
}

impl FileReader {
    /// The next bytes, up to 64 KB, or `None` at the end of the file.
    ///
    /// After an error, or if this future was dropped before it was ready,
    /// the place in the file is lost: open the file again.
    pub async fn next(&mut self) -> Result<Option<Vec<u8>>, FileError> {
        let mut source = match std::mem::replace(&mut self.source, Source::Lost) {
            Source::Open(source) => source,
            Source::Ended => {
                self.source = Source::Ended;
                return Ok(None);
            }
            Source::Lost => return Err(FileError::Other("the reader was interrupted".into())),
        };
        let (source, read) = on_io(move || {
            let mut piece = Vec::new();
            let read = source.by_ref().take(PIECE as u64).read_to_end(&mut piece);
            (source, read.map(|_| piece))
        })
        .await;
        let piece = read?;
        if piece.is_empty() {
            self.source = Source::Ended;
            return Ok(None);
        }
        self.source = Source::Open(source);
        Ok(Some(piece))
    }
}

/// A folder the user picked. The app may list it, and read, create and
/// delete files in it, until it restarts; [`PickedFolder::keep`] makes that
/// last.
#[derive(Clone)]
pub struct PickedFolder {
    host: Arc<dyn Host>,
    item: Item,
    name: String,
}

impl fmt::Debug for PickedFolder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PickedFolder")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// The same folder.
impl PartialEq for PickedFolder {
    fn eq(&self, other: &Self) -> bool {
        self.item.location == other.item.location
    }
}

impl Eq for PickedFolder {}

/// Something in a [`PickedFolder`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderEntry {
    /// A file.
    File(PickedFile),
    /// A folder inside it, which can be listed in turn.
    Folder(PickedFolder),
}

impl FolderEntry {
    /// The file's or the folder's name.
    pub fn name(&self) -> &str {
        match self {
            FolderEntry::File(file) => file.name(),
            FolderEntry::Folder(folder) => folder.name(),
        }
    }
}

impl PickedFolder {
    /// The folder behind `item`, if the platform can still describe it.
    pub(crate) fn picked(host: Arc<dyn Host>, item: Item) -> Result<Self, FileError> {
        let name = host.describe(&item)?.name;
        Ok(PickedFolder { host, item, name })
    }

    fn file_in(&self, item: Item, info: Info) -> PickedFile {
        PickedFile {
            host: self.host.clone(),
            item,
            info,
            folder: Some(self.item.location.clone()),
            refused: None,
        }
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The folders in it, then the files the filter lets through
    /// (`FileFilter::new()` for all of them), each by name.
    pub async fn list(&self, filter: FileFilter) -> Result<Vec<FolderEntry>, FileError> {
        let (host, item) = (self.host.clone(), self.item.clone());
        let mut all = on_io(move || host.list(&item)).await?;
        all.retain(|(_, info)| {
            info.folder
                || filter.accepts(
                    &info.name,
                    info.mime_type.as_deref(),
                    info.type_extension.as_deref(),
                )
        });
        all.sort_by_cached_key(|(_, info)| {
            (!info.folder, info.name.to_lowercase(), info.name.clone())
        });
        let entry = |(item, info): (Item, Info)| {
            if info.folder {
                FolderEntry::Folder(PickedFolder {
                    host: self.host.clone(),
                    item,
                    name: info.name,
                })
            } else {
                FolderEntry::File(self.file_in(item, info))
            }
        };
        Ok(all.into_iter().map(entry).collect())
    }

    /// The file called `name` directly in it, if there is one.
    pub async fn file(&self, name: &str) -> Result<Option<PickedFile>, FileError> {
        let (host, item, name) = (self.host.clone(), self.item.clone(), name.to_string());
        let found = on_io(move || {
            let mut all = host.list(&item)?.into_iter();
            Ok::<_, FileError>(all.find(|(_, info)| !info.folder && info.name == name))
        })
        .await?;
        Ok(found.map(|(item, info)| self.file_in(item, info)))
    }

    /// The contents of the file called `name`.
    pub async fn read(&self, name: &str) -> Result<Vec<u8>, FileError> {
        match self.file(name).await? {
            Some(file) => file.read().await,
            None => Err(FileError::NotFound(format!("{name} in {}", self.name))),
        }
    }

    /// Creates an empty file, to [`write`](PickedFile::write) to. It never
    /// replaces one: a name that is taken gives [`FileError::Exists`]
    /// ([`PickedFolder::file`] finds that file).
    ///
    /// Read its [`name`](PickedFile::name) back: a provider may change it.
    pub async fn create(&self, name: &str) -> Result<PickedFile, FileError> {
        if !valid_name(name) {
            return Err(FileError::InvalidName(name.to_string()));
        }
        let (host, item, name) = (self.host.clone(), self.item.clone(), name.to_string());
        let (item, info) = on_io(move || host.create(&item, &name)).await?;
        Ok(self.file_in(item, info))
    }

    /// Deletes a file listed or created in this folder. It does not go to a
    /// bin: the user cannot get it back.
    pub async fn delete(&self, file: &PickedFile) -> Result<(), FileError> {
        if file.folder.as_ref() != Some(&self.item.location) {
            return Err(FileError::NotFound(format!(
                "{} in {}",
                file.name(),
                self.name
            )));
        }
        let (host, item) = (self.host.clone(), file.item.clone());
        on_io(move || host.delete(&item)).await
    }

    /// Asks the system to remember that the app may use this folder, and
    /// returns a string to store. After a restart
    /// [`Files::reopen`](crate::Files::reopen) turns it back into the
    /// folder.
    ///
    /// Call it again after reopening and store the new string: iOS's goes
    /// out of date when the folder moves.
    pub async fn keep(&self) -> Result<String, FileError> {
        let (host, item) = (self.host.clone(), self.item.clone());
        on_io(move || host.keep(&item)).await
    }
}

/// Whether a file can be called `name`, on both platforms.
fn valid_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name.contains(['/', '\0'])
        && !name.contains(char::is_control)
}
