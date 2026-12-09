use core::fmt;

use x25519_dalek::x25519;

use crate::{AgreementError, PublicKey};

impl fmt::Debug for AgreedSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AgreedSecret")
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct AgreedSecret([u8; 32]);

impl AgreedSecret {
    pub fn agree(scalar: &[u8; 32], peer: &PublicKey) -> Result<Self, AgreementError> {
        let secret = x25519(*scalar, *peer.as_bytes());
        if secret == [0; 32] {
            return Err(AgreementError::ZeroSecret);
        }
        Ok(Self(secret))
    }

    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}
