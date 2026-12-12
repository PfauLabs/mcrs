use core::error::Error;
use core::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RsaKeyGenerationError {
    Generation,
    PublicKeyEncoding,
}

impl fmt::Display for RsaKeyGenerationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Generation => formatter.write_str("the RSA key generation failed"),
            Self::PublicKeyEncoding => formatter.write_str("the public key does not encode"),
        }
    }
}

impl Error for RsaKeyGenerationError {}
