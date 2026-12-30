use std::fs::File;
use std::io::{Error, ErrorKind, Result};
use std::sync::Arc;

use mcrs_zip::{TreeChild, ZipTree};

use crate::DirectoryEntry;

#[derive(Clone, Debug)]
pub struct ZipPack(Arc<Archive>);

#[derive(Debug)]
struct Archive {
    file: File,
    files: ZipTree,
}

impl ZipPack {
    pub fn new(file: File, files: ZipTree) -> Self {
        Self(Arc::new(Archive { file, files }))
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        let entry = self.0.files.file(path).ok_or(ErrorKind::NotFound)?;
        let extent = entry.extent();
        let len = extent.end.saturating_sub(extent.start);
        let len = usize::try_from(len).map_err(|_| ErrorKind::FileTooLarge)?;
        let mut held = vec![0; len];
        read_exact_at(&self.0.file, &mut held, extent.start)?;
        entry
            .inflate(&held)
            .map_err(|error| Error::new(ErrorKind::InvalidData, error))
    }

    pub fn list(&self, directory: &str) -> Result<Vec<DirectoryEntry>> {
        let children = self
            .0
            .files
            .children(directory)
            .ok_or(ErrorKind::NotFound)?;
        Ok(children
            .map(|child| match child {
                TreeChild::File(name) => DirectoryEntry {
                    name: name.to_owned(),
                    directory: false,
                },
                TreeChild::Directory(name) => DirectoryEntry {
                    name: name.to_owned(),
                    directory: true,
                },
            })
            .collect())
    }

    pub fn is_directory(&self, path: &str) -> bool {
        self.0.files.holds(path)
    }
}

#[cfg(unix)]
fn read_exact_at(file: &File, held: &mut [u8], offset: u64) -> Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, held, offset)
}

#[cfg(windows)]
fn read_exact_at(file: &File, mut held: &mut [u8], mut offset: u64) -> Result<()> {
    while !held.is_empty() {
        let read = match std::os::windows::fs::FileExt::seek_read(file, held, offset) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => 0,
            Err(error) => return Err(error),
        };
        held = held.get_mut(read..).unwrap_or_default();
        offset = offset.saturating_add(read as u64);
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn read_exact_at(_: &File, _: &mut [u8], _: u64) -> Result<()> {
    Err(ErrorKind::Unsupported.into())
}
