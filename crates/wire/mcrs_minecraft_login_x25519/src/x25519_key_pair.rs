use core::fmt;

use x25519_dalek::StaticSecret;
use x25519_dalek::rand_core::CryptoRng;

use crate::{AgreedSecret, AgreementError, PublicKey};

#[derive(Clone)]
pub struct X25519KeyPair {
    secret: StaticSecret,
    public: PublicKey,
}

impl fmt::Debug for X25519KeyPair {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("X25519KeyPair")
            .field("public", &self.public)
            .finish_non_exhaustive()
    }
}

impl X25519KeyPair {
    pub fn generate<R: CryptoRng + ?Sized>(rng: &mut R) -> Self {
        Self::from_secret(StaticSecret::random_from_rng(rng))
    }

    #[must_use]
    pub fn from_secret_bytes(bytes: [u8; 32]) -> Self {
        Self::from_secret(StaticSecret::from(bytes))
    }

    fn from_secret(secret: StaticSecret) -> Self {
        let public = PublicKey::from_bytes(x25519_dalek::PublicKey::from(&secret).to_bytes());
        Self { secret, public }
    }

    #[must_use]
    pub const fn public(&self) -> &PublicKey {
        &self.public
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
