#[derive(Debug, thiserror::Error)]
#[error("the data pack report: {0}")]
pub struct DeclarationError(#[from] serde_json::Error);
