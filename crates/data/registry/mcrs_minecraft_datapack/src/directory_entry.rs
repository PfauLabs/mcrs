use std::io::Result;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryEntry {
    pub name: String,
    pub directory: bool,
}

pub(crate) fn list_directory(path: &Path) -> Result<Vec<DirectoryEntry>> {
    let mut listed = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let directory = entry.file_type()?.is_dir();
        if let Ok(name) = entry.file_name().into_string() {
            listed.push(DirectoryEntry { name, directory });
        }
    }
    Ok(listed)
}
