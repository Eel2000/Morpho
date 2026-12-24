//! Android: `MorphoFiles` in the Kotlin host, which shows the Storage
//! Access Framework's pickers and talks to the `ContentResolver`. A file is
//! read and written here, through the descriptor its provider opened.

use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::ManuallyDrop;
use std::os::fd::FromRawFd;

use morpho_android::platform::{self, Arg};

use crate::host::{Answer, Host, Info, Item, Request};
use crate::FileError;

const CLASS: &str = "dev.morpho.MorphoFiles";

// The kinds of picker, as in `MorphoFiles.kt`.
const FILE: i32 = 0;
const FILES: i32 = 1;
const FOLDER: i32 = 2;
const SAVE: i32 = 3;

pub(crate) struct Platform;

fn other(e: impl std::fmt::Display) -> FileError {
    FileError::Other(e.to_string())
}

/// Calls a method of `MorphoFiles` that answers with lines, and gives
/// those of its items.
fn ask(method: &str, sig: &str, args: &[Arg<'_>]) -> Result<Vec<String>, FileError> {
    let answer = platform::call_static_string(CLASS, method, sig, args)
        .map_err(other)?
        .unwrap_or_default();
    let mut lines = answer.lines().map(String::from);
    match lines.next().as_deref() {
        Some("ok") => Ok(lines.collect()),
        Some("error") => {
            let kind = lines.next().unwrap_or_default();
            let message = lines.next().unwrap_or_default();
            Err(match kind.as_str() {
                "denied" => FileError::Denied(message),
                "missing" => FileError::NotFound(message),
                "exists" => FileError::Exists(message),
                _ => FileError::Other(message),
            })
        }
        _ => Err(other(format!("MorphoFiles.{method} gave no answer"))),
    }
}

/// The same, for the methods that take the context and a URI.
fn ask_about(method: &str, uri: &str) -> Result<Vec<String>, FileError> {
    ask(
        method,
        "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
        &[Arg::Context, Arg::Str(uri)],
    )
}

fn item(location: &str) -> Item {
    Item {
        location: location.to_string(),
        access: None,
    }
}

/// An item's line: URI, name, size, MIME type, folder, extension.
fn parse(line: &str) -> Result<(Item, Info), FileError> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [uri, name, size, mime_type, folder, extension] = fields[..] else {
        return Err(other(format!("MorphoFiles sent {line:?}")));
    };
    let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
    let info = Info {
        name: name.to_string(),
        size: size.parse().ok(),
        mime_type: some(mime_type),
        type_extension: some(extension),
        folder: folder == "1",
    };
    Ok((item(uri), info))
}

fn first(lines: Vec<String>) -> Result<(Item, Info), FileError> {
    let line = lines.first();
    parse(line.ok_or_else(|| other("MorphoFiles sent no item"))?)
}

impl Host for Platform {
    fn pick(&self, request: Request, answer: Answer) {
        let (kind, name, filter) = match request {
            Request::Open { filter, multiple } => {
                (if multiple { FILES } else { FILE }, String::new(), filter)
            }
            Request::Folder => (FOLDER, String::new(), Default::default()),
            Request::Save { name, filter } => (SAVE, name, filter),
        };
        let id = platform::on_text_result(move |code, text| {
            let text = text.unwrap_or_default();
            let _ = answer.send(if code == 0 {
                Ok(text.lines().map(item).collect())
            } else {
                Err(FileError::Other(text))
            });
        });
        let shown = platform::call_static_void(
            CLASS,
            "pick",
            "(ILjava/lang/String;[Ljava/lang/String;[Ljava/lang/String;J)V",
            &[
                Arg::Int(kind),
                Arg::Str(&name),
                Arg::Strs(filter.mime_types()),
                Arg::Strs(filter.wanted_extensions()),
                Arg::Long(id),
            ],
        );
        if let Err(e) = shown {
            log::warn!("morpho-files: {e}");
            platform::forget(id); // and the answer: the pick is cancelled
        }
    }

    /// By MIME type only.
    fn filters_exactly(&self) -> bool {
        false
    }

    fn describe(&self, item: &Item) -> Result<Info, FileError> {
        first(ask_about("describe", &item.location)?).map(|(_, info)| info)
    }

    fn open(&self, item: &Item) -> Result<Box<dyn Read + Send>, FileError> {
        Ok(Box::new(Opened::new(&item.location, "r")?))
    }

    fn write(&self, item: &Item, bytes: &[u8]) -> Result<(), FileError> {
        let mut file = Opened::new(&item.location, "wt")?;
        file.file.write_all(bytes)?;
        file.close()
    }

    fn list(&self, folder: &Item) -> Result<Vec<(Item, Info)>, FileError> {
        let lines = ask_about("list", &folder.location)?;
        lines.iter().map(|line| parse(line)).collect()
    }

    fn create(&self, folder: &Item, name: &str) -> Result<(Item, Info), FileError> {
        first(ask(
            "create",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[Arg::Context, Arg::Str(&folder.location), Arg::Str(name)],
        )?)
    }

    fn delete(&self, item: &Item) -> Result<(), FileError> {
        ask_about("delete", &item.location).map(drop)
    }

    /// The folder's URI: the permission itself is kept by the system.
    fn keep(&self, folder: &Item) -> Result<String, FileError> {
        ask_about("keep", &folder.location)?;
        Ok(folder.location.clone())
    }

    fn reopen(&self, kept: &str) -> Result<Option<Item>, FileError> {
        let lines = ask_about("reopen", kept)?;
        Ok(lines.first().map(|_| item(kept)))
    }
}

/// A file Kotlin opened, until it is closed there.
struct Opened {
    key: i32,
    /// Kotlin's `ParcelFileDescriptor` owns the descriptor and closes it.
    file: ManuallyDrop<File>,
    closed: bool,
}

impl Opened {
    fn new(uri: &str, mode: &str) -> Result<Self, FileError> {
        let lines = ask(
            "open",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[Arg::Context, Arg::Str(uri), Arg::Str(mode)],
        )?;
        let numbers = lines.first().and_then(|line| {
            let (key, fd) = line.split_once('\t')?;
            Some((key.parse().ok()?, fd.parse().ok()?))
        });
        let (key, fd) = numbers.ok_or_else(|| other("MorphoFiles sent no descriptor"))?;
        Ok(Opened {
            key,
            // SAFETY: a descriptor Kotlin keeps open until `close` is called
            // with `key`, after which the file is not used again; it is
            // never closed here.
            file: ManuallyDrop::new(unsafe { File::from_raw_fd(fd) }),
            closed: false,
        })
    }

    /// Closes it, which tells its provider that a write is complete.
    fn close(mut self) -> Result<(), FileError> {
        self.closed = true;
        ask("close", "(I)Ljava/lang/String;", &[Arg::Int(self.key)]).map(drop)
    }
}

impl Read for Opened {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read(buf)?;
        if n == 0 && !buf.is_empty() {
            // A provider that sends the file through a pipe may have failed
            // half-way: the end of the pipe is not the end of the file.
            ask("checkEnd", "(I)Ljava/lang/String;", &[Arg::Int(self.key)])
                .map_err(io::Error::other)?;
        }
        Ok(n)
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        if !self.closed {
            if let Err(e) = ask("close", "(I)Ljava/lang/String;", &[Arg::Int(self.key)]) {
                log::warn!("morpho-files: {e}");
            }
        }
    }
}
