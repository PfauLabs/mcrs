use core::error::Error;
use core::fmt;

#[derive(Debug)]
#[non_exhaustive]
pub enum RsaLoginError {
    InvalidPublicKey,
    EncryptionFailed,
    DecryptionFailed,
    SecretLength { len: usize },
    ChallengeMismatch { secret: SharedSecret },
    ServerIdNotLatin1,
}

impl fmt::Display for RsaLoginError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPublicKey => formatter.write_str("the public key is not a valid RSA key"),
            Self::EncryptionFailed => formatter.write_str("the encryption failed"),
            Self::DecryptionFailed => formatter.write_str("the decryption failed"),
            Self::SecretLength { len } => {
                write!(formatter, "the shared secret has {len} bytes, not 16")
            }
            Self::ChallengeMismatch { .. } => formatter.write_str("the challenge does not match"),
            Self::ServerIdNotLatin1 => {
                formatter.write_str("the server id has a character outside ISO 8859-1")
            }
        }
    }
}

impl Error for RsaLoginError {}

pub struct SharedSecret([u8; 16]);

impl SharedSecret {
    pub(crate) const fn new(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

impl fmt::Debug for SharedSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SharedSecret")
            .finish_non_exhaustive()
    }
}
