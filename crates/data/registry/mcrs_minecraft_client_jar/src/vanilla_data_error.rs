use std::path::PathBuf;

use crate::JarError;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum VanillaDataError {
    #[error("the system names no cache directory for the vanilla data pack")]
    NoCacheDir,
    #[error("the system names no home for the launcher directory a download goes to")]
    NoLauncherDir,
    #[error("{} is not the client jar of {id}", path.display())]
    NotTheRelease { path: PathBuf, id: &'static str },
    #[error("no launcher has installed the client jar of {id}")]
    NotInstalled { id: &'static str },
    #[error("the client jar is not a readable zip: {0}")]
    MalformedJar(JarError),
    #[error("the client jar holds no version.json")]
    NoVersionFile,
    #[error("the client jar holds no {name}")]
    NoEntry { name: String },
    #[error("the client jar entry {name} is not valid: {source}")]
    MalformedEntry {
        name: String,
        source: serde_json::Error,
    },
    #[error("the client jar entry {name} is not a plain relative path")]
    UnsafeEntry { name: String },
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}
