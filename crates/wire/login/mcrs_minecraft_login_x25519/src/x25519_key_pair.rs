use core::error::Error;
use core::fmt;

use x25519_dalek::StaticSecret;
use x25519_dalek::rand_core::CryptoRng;

use crate::{AgreedSecret, PublicKey};

#[derive(Clone)]
pub struct X25519KeyPair {
    secret: StaticSecret,
}

impl fmt::Debug for X25519KeyPair {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("X25519KeyPair")
            .field("public", &self.public())
            .finish_non_exhaustive()
    }
}

impl X25519KeyPair {
    pub fn generate<R: CryptoRng + ?Sized>(rng: &mut R) -> Self {
        Self {
            secret: StaticSecret::random_from_rng(rng),
        }
    }

    #[must_use]
    pub fn from_secret_bytes(bytes: [u8; 32]) -> Self {
        Self {
            secret: StaticSecret::from(bytes),
        }
    }

    #[must_use]
    pub fn public(&self) -> PublicKey {
        PublicKey::from_bytes(x25519_dalek::PublicKey::from(&self.secret).to_bytes())
    }

    pub fn agree(&self, peer: &PublicKey) -> Result<AgreedSecret, AgreementError> {
        let peer = x25519_dalek::PublicKey::from(*peer.as_bytes());
        let shared = self.secret.diffie_hellman(&peer);
        if !shared.was_contributory() {
            return Err(AgreementError::ZeroSecret);
        }
        Ok(AgreedSecret::from_bytes(shared.to_bytes()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AgreementError {
    ZeroSecret,
}

impl fmt::Display for AgreementError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroSecret => formatter.write_str("the key agreement gave an all-zero secret"),
        }
    }
}

impl Error for AgreementError {}
