use std::fs;
use std::path::Path;

use mcrs_minecraft_client_jar::Directory;

use crate::error::UpdateError;

const VERSION_FILE: &str = "version.json";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub written: Vec<String>,
    pub deleted: Vec<String>,
}

pub(crate) fn check(label: &str, path: &str) -> Result<(), UpdateError> {
    if path.contains('\\') {
        return Err(UpdateError::PathBackslash {
            label: label.to_owned(),
        });
    }
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(UpdateError::PathNotRelative {
                label: label.to_owned(),
            });
        }
    }
    Ok(())
}

pub fn version_from_jar(jar: &[u8]) -> Result<Vec<u8>, UpdateError> {
    Directory::of(jar)?
        .read(jar, |name| name == VERSION_FILE)?
        .pop()
        .map(|(_, bytes)| bytes)
        .ok_or(UpdateError::NoVersionFile { file: VERSION_FILE })
}

pub(crate) fn write_if_changed(dir: &Path, path: &str, bytes: &[u8]) -> Result<bool, UpdateError> {
    let full = dir.join(path);
    if fs::read(&full).is_ok_and(|held| held == bytes) {
        return Ok(false);
    }
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|error| UpdateError::io(parent, error))?;
    }
    fs::write(&full, bytes).map_err(|error| UpdateError::io(&full, error))?;
    Ok(true)
}
