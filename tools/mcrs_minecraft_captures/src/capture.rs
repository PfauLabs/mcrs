use std::fs;
use std::path::PathBuf;

use crate::{CaptureError, Entry, Files, Output};

#[derive(Debug, Clone)]
pub struct Capture {
    pub root: PathBuf,
    pub entry: Entry,
}

impl Capture {
    #[must_use]
    pub fn file_in(&self, to: &str, name: &str) -> CaptureFile {
        CaptureFile {
            root: self.root.clone(),
            to: to.to_owned(),
            name: name.to_owned(),
        }
    }

    pub fn single_file(&self) -> Result<CaptureFile, CaptureError> {
        match self.entry.outputs.as_slice() {
            [
                Output {
                    files: Files::Named(file),
                    to,
                },
            ] => Ok(self.file_in(to, file)),
            _ => Err(CaptureError::NotOneFile {
                name: self.entry.name.clone(),
                outputs: self.entry.output_names(),
            }),
        }
    }

    pub fn text(&self) -> Result<String, CaptureError> {
        self.single_file()?.text()
    }
}

#[derive(Debug, Clone)]
pub struct CaptureFile {
    root: PathBuf,
    to: String,
    pub name: String,
}

impl CaptureFile {
    #[must_use]
    pub fn path(&self) -> String {
        format!("{}/{}", self.to, self.name)
    }

    pub fn bytes(&self) -> Result<Vec<u8>, CaptureError> {
        fs::read(self.root.join(&self.to).join(&self.name)).map_err(|source| CaptureError::Read {
            path: self.path(),
            source,
        })
    }

    pub fn text(&self) -> Result<String, CaptureError> {
        String::from_utf8(self.bytes()?).map_err(|_| CaptureError::NotText { path: self.path() })
    }
}
