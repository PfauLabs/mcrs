use mcrs_zip::ZipError;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum JarError {
    #[error(transparent)]
    Zip(#[from] ZipError),
    #[error("{name} is not in the bytes held")]
    EntryNotHeld { name: String },
    #[error("assets/{name} has no entry")]
    NoEntry { name: String },
    #[cfg(not(target_family = "wasm"))]
    #[error(transparent)]
    Http(Box<ureq::Error>),
}
