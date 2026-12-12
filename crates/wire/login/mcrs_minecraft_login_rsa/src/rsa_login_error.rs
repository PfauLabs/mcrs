use core::error::Error;
use core::fmt;

use crate::SharedSecret;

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
