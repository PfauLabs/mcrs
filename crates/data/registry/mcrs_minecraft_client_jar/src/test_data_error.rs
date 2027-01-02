#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TestDataError {
    #[error(
        "the vanilla data pack is unavailable: {0}; `cargo run -p mcrs_minecraft_client_jar --example fetch` installs it"
    )]
    Unavailable(String),
    #[error("{registry}: {message}")]
    Registry { registry: String, message: String },
    #[error("{path}: {message}")]
    File { path: String, message: String },
}
