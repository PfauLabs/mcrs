use alloc::vec::Vec;
use core::error::Error;
use core::fmt;

use rsa::PrivateKey;
use rsa::pkcs8::EncodePublicKey;
use rsa::rand_core::CryptoRng;

pub const RSA_KEY_BITS: usize = 1024;

#[derive(Clone)]
pub struct RsaServerKey {
    private: PrivateKey,
    public_der: Vec<u8>,
}

impl fmt::Debug for RsaServerKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RsaServerKey")
            .finish_non_exhaustive()
    }
}

impl RsaServerKey {
    pub fn generate<R: CryptoRng + ?Sized>(rng: &mut R) -> Result<Self, RsaKeyGenerationError> {
        let private =
            PrivateKey::new(rng, RSA_KEY_BITS).map_err(|_| RsaKeyGenerationError::Generation)?;
        let public_der = private
            .to_public_key()
            .to_public_key_der()
            .map_err(|_| RsaKeyGenerationError::PublicKeyEncoding)?
            .into_vec();
        Ok(Self {
            private,
            public_der,
        })
    }

    #[must_use]
    pub fn public_der(&self) -> &[u8] {
        &self.public_der
    }

    #[must_use]
    pub const fn private(&self) -> &PrivateKey {
        &self.private
    }
}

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
