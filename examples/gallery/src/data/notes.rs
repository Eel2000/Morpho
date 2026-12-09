use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use morpho_core::paths;

/// Where the "Services and files" screen keeps its note: a file in the
/// app's data folder, or (for a preview or a test) memory. A cheap handle,
/// cloned into every screen that reads it.
#[derive(Clone)]
pub enum Notes {
    File(PathBuf),
    Memory(Rc<RefCell<String>>),
}

impl Notes {
    /// The note kept in `note.txt` in the app's data folder.
    pub fn file() -> Self {
        Notes::File(paths::data_dir().join("note.txt"))
    }

    /// A note that lives in memory only, starting as `text`.
    pub fn memory(text: &str) -> Self {
        Notes::Memory(Rc::new(RefCell::new(text.to_string())))
    }

    /// Where the note is: a path, or "memory".
    pub fn place(&self) -> String {
        match self {
            Notes::File(path) => path.display().to_string(),
            Notes::Memory(_) => "memory".to_string(),
        }
    }

    /// The saved note; empty if none was saved yet.
    pub fn load(&self) -> String {
        match self {
            Notes::File(path) => std::fs::read_to_string(path).unwrap_or_default(),
            Notes::Memory(text) => text.borrow().clone(),
        }
    }

    pub fn save(&self, text: &str) -> std::io::Result<()> {
        match self {
            Notes::File(path) => std::fs::write(path, text),
            Notes::Memory(note) => {
                *note.borrow_mut() = text.to_string();
                Ok(())
            }
        }
    }
}
