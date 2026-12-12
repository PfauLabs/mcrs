use core::error::Error;
use core::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyDecodeError {
    TooLong { len: usize },
    Malformed,
    NotX25519,
}

impl fmt::Display for KeyDecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong { len } => write!(formatter, "the encoded key has {len} bytes"),
            Self::Malformed => formatter.write_str("the bytes are not an X25519 public key"),
            Self::NotX25519 => formatter.write_str("the key is not on the curve X25519"),
        }
    }
}

impl Error for KeyDecodeError {}
