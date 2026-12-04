use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TestDataError {
    #[error(
        "the vanilla data pack is unavailable: {0}; `cargo run -p mcrs_minecraft_client_jar --example fetch` installs it"
    )]
    Unavailable(String),
    #[error("{registry}: {message}")]
    Registry { registry: String, message: String },
    #[error("the data pack ships no {0} files")]
    Empty(String),
    #[error("{path:?}: {message}")]
    File { path: PathBuf, message: String },
}
