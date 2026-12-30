use std::io::Result;
use std::path::PathBuf;

use crate::directory_entry::list_directory;
use crate::{DirectoryEntry, ZipPack};

#[derive(Clone, Debug)]
pub enum PackStorage {
    Directory(PathBuf),
    Zip(ZipPack),
}

impl PackStorage {
    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        match self {
            Self::Directory(root) => std::fs::read(root.join(path)),
            Self::Zip(pack) => pack.read(path),
        }
    }

    pub fn list(&self, directory: &str) -> Result<Vec<DirectoryEntry>> {
        match self {
            Self::Directory(root) => list_directory(&root.join(directory)),
            Self::Zip(pack) => pack.list(directory),
        }
    }
}
