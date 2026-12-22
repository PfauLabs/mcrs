use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum CertificateHashError {
    #[error("a SHA-256 certificate hash is 64 hex digits, got {0}")]
    Length(usize),
    #[error("a SHA-256 certificate hash holds hex digits only")]
    Digit,
}
