use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::error::KeysError;

pub struct CrateDirs(BTreeMap<String, String>);

#[derive(Deserialize)]
struct Metadata {
    workspace_root: String,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: String,
    features: BTreeMap<String, Vec<String>>,
}

impl Metadata {
    fn read(root: &Path) -> Result<Self, KeysError> {
        let output = Command::new("cargo")
            .args(["metadata", "--format-version", "1", "--no-deps"])
            .current_dir(root)
            .output()
            .map_err(KeysError::CargoSpawn)?;
        if !output.status.success() {
            return Err(KeysError::CargoFailed {
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        serde_json::from_slice(&output.stdout).map_err(KeysError::CargoOutput)
    }
}

pub fn default_features(root: &Path) -> Result<Vec<String>, KeysError> {
    let metadata = Metadata::read(root)?;
    let manifest = Path::new(&metadata.workspace_root).join("Cargo.toml");
    Ok(metadata
        .packages
        .into_iter()
        .find(|package| Path::new(&package.manifest_path) == manifest)
        .and_then(|mut package| package.features.remove("default"))
        .unwrap_or_default())
}

impl CrateDirs {
    pub fn read(root: &Path) -> Result<Self, KeysError> {
        let metadata = Metadata::read(root)?;
        let workspace = Path::new(&metadata.workspace_root);
        metadata
            .packages
            .into_iter()
            .map(|package| {
                let manifest = Path::new(&package.manifest_path);
                let dir = manifest
                    .parent()
                    .and_then(|dir| dir.strip_prefix(workspace).ok())
                    .ok_or_else(|| KeysError::ManifestOutsideWorkspace(manifest.to_path_buf()))?;
                let dir = dir
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/");
                Ok((package.name, dir))
            })
            .collect()
    }

    pub(crate) fn has(&self, krate: &str) -> bool {
        self.0.contains_key(krate)
    }

    pub(crate) fn dir(&self, krate: &str) -> Result<&str, KeysError> {
        self.0
            .get(krate)
            .map(String::as_str)
            .ok_or_else(|| KeysError::NotWorkspaceMember {
                krate: krate.to_owned(),
            })
    }

    pub fn file(&self, krate: &str, file: &str) -> Result<String, KeysError> {
        Ok(below(self.dir(krate)?, file))
    }

    pub(crate) fn source(&self, krate: &str, module: &str) -> Result<String, KeysError> {
        self.file(krate, &format!("src/{module}.rs"))
    }

    pub(crate) fn sources(&self) -> impl Iterator<Item = String> {
        self.0.values().map(|dir| below(dir, "src"))
    }

    pub(crate) fn owner_of<'a>(&'a self, path: &'a str) -> Option<(&'a str, &'a str)> {
        self.0.iter().find_map(|(krate, dir)| {
            let file = if dir.is_empty() {
                path.strip_prefix("src/")
            } else {
                path.strip_prefix(dir.as_str())?.strip_prefix("/src/")
            }?;
            Some((krate.as_str(), file))
        })
    }
}

impl FromIterator<(String, String)> for CrateDirs {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(pairs: I) -> Self {
        CrateDirs(pairs.into_iter().collect())
    }
}

fn below(dir: &str, path: &str) -> String {
    if dir.is_empty() {
        path.to_owned()
    } else {
        format!("{dir}/{path}")
    }
}
