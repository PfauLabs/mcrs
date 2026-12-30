use std::path::PathBuf;

use crate::JarError;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum VanillaDataError {
    #[error("the system names no home for the launcher directory a download goes to")]
    NoLauncherDir,
    #[error("{} is not the client jar of {id}", path.display())]
    NotTheRelease { path: PathBuf, id: &'static str },
    #[error("no launcher has installed the client jar of {id}")]
    NotInstalled { id: &'static str },
    #[error("the client jar is not a readable zip: {0}")]
    MalformedJar(JarError),
    #[error("the data pack in {} is damaged", path.display())]
    Damaged { path: PathBuf },
    #[error("the client jar holds no version.json")]
    NoVersionFile,
    #[error("the client jar holds no {name}")]
    NoEntry { name: String },
    #[error("the client jar entry {name} is not valid: {source}")]
    MalformedEntry {
        name: String,
        source: serde_json::Error,
    },
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}
