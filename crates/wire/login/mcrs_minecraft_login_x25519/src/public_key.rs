use core::error::Error;
use core::fmt;

const X25519_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00,
];
const X25519_NULL_PREFIX: [u8; 14] = [
    0x30, 0x2c, 0x30, 0x07, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x05, 0x00, 0x03, 0x21, 0x00,
];
const X448_PREFIX: [u8; 12] = [
    0x30, 0x42, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6f, 0x03, 0x39, 0x00,
];
const X448_LEN: usize = 68;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKey([u8; 32]);

impl PublicKey {
    pub const ENCODED_LEN: usize = 44;
    pub const MAX_ENCODED_LEN: usize = 384;

    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    #[must_use]
    pub fn encode(&self) -> [u8; Self::ENCODED_LEN] {
        let mut encoded = [0; Self::ENCODED_LEN];
        let bytes = X25519_PREFIX.iter().chain(&self.0);
        for (slot, byte) in encoded.iter_mut().zip(bytes) {
            *slot = *byte;
        }
        encoded
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, KeyDecodeError> {
        if bytes.len() > Self::MAX_ENCODED_LEN {
            return Err(KeyDecodeError::TooLong { len: bytes.len() });
        }
        if let Some(value) = bytes.strip_prefix(&X25519_PREFIX) {
            return Self::from_value(value);
        }
        if let Some(value) = bytes.strip_prefix(&X25519_NULL_PREFIX) {
            return Self::from_value(value);
        }
        if bytes.len() == X448_LEN && bytes.starts_with(&X448_PREFIX) {
            return Err(KeyDecodeError::NotX25519);
        }
        Err(KeyDecodeError::Malformed)
    }

    fn from_value(value: &[u8]) -> Result<Self, KeyDecodeError> {
        let value: [u8; 32] = value.try_into().map_err(|_| KeyDecodeError::Malformed)?;
        Ok(Self(value))
    }
}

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
