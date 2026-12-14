use std::io;
use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReportError {
    #[error("{}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("{}: {source}", path.display())]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("{definitions}: {source}")]
    Definitions {
        definitions: String,
        source: serde_json::Error,
    },
    #[error("registries.json: no registry {registry}")]
    NoRegistry { registry: String },
    #[error(
        "{definitions}: the keys differ from the registry {registry}: missing {missing:?}, extra {extra:?}"
    )]
    KeysDiffer {
        definitions: String,
        registry: String,
        missing: Vec<String>,
        extra: Vec<String>,
    },
}
