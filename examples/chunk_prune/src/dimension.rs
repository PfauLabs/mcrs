use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Context;

pub const REGION: &str = "region";
pub const ENTITIES: &str = "entities";
pub const POI: &str = "poi";

pub struct Dimension {
    pub name: String,
    pub directory: PathBuf,
}

impl Dimension {
    pub fn find_all(world: &Path) -> anyhow::Result<Vec<Self>> {
        let root = world.join("dimensions");
        let mut found = Vec::new();
        for namespace in directories(&root)? {
            let mut pending = directories(&namespace)?;
            while let Some(directory) = pending.pop() {
                pending.extend(directories(&directory)?);
                if directory.join(REGION).is_dir() {
                    found.push(Self {
                        name: dimension_name(&namespace, &directory),
                        directory,
                    });
                }
            }
        }
        found.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        Ok(found)
    }

    pub fn folder(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }
}

fn dimension_name(namespace: &Path, directory: &Path) -> String {
    let id = namespace.file_name().unwrap_or_default().to_string_lossy();
    let path: Vec<_> = directory
        .strip_prefix(namespace)
        .unwrap_or(directory)
        .iter()
        .map(|part| part.to_string_lossy())
        .collect();
    format!("{id}:{}", path.join("/"))
}

fn directories(parent: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut directories = Vec::new();
    for path in entries(parent)? {
        if path.is_dir() {
            directories.push(path);
        }
    }
    Ok(directories)
}

pub fn entries(directory: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let listed = match fs::read_dir(directory) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        listed => listed.and_then(|entries| entries.map(|entry| Ok(entry?.path())).collect()),
    };
    listed.with_context(|| directory.display().to_string())
}
