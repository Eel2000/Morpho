//! The desktop preview has no pickers: each one is cancelled at once.

use std::io::Read;

use crate::host::{Answer, Host, Info, Item, Request};
use crate::FileError;

pub(crate) struct Platform;

fn none<T>() -> Result<T, FileError> {
    Err(FileError::Other(
        "the desktop preview has no file pickers".into(),
    ))
}

impl Host for Platform {
    fn pick(&self, request: Request, answer: Answer) {
        log::info!("morpho-files: the desktop preview would show {request:?}");
        let _ = answer.send(Ok(Vec::new()));
    }

    fn filters_exactly(&self) -> bool {
        true
    }

    fn describe(&self, _: &Item) -> Result<Info, FileError> {
        none()
    }

    fn open(&self, _: &Item) -> Result<Box<dyn Read + Send>, FileError> {
        none()
    }

    fn write(&self, _: &Item, _: &[u8]) -> Result<(), FileError> {
        none()
    }

    fn list(&self, _: &Item) -> Result<Vec<(Item, Info)>, FileError> {
        none()
    }

    fn create(&self, _: &Item, _: &str) -> Result<(Item, Info), FileError> {
        none()
    }

    fn delete(&self, _: &Item) -> Result<(), FileError> {
        none()
    }

    fn keep(&self, _: &Item) -> Result<String, FileError> {
        none()
    }

    fn reopen(&self, _: &str) -> Result<Option<Item>, FileError> {
        Ok(None)
    }
}
