use alloc::vec::Vec;

use rsa::pkcs8::DecodePublicKey;
use rsa::rand_core::TryCryptoRng;
use rsa::{Pkcs1v15Encrypt, PrivateKey, PublicKey};

use crate::{RsaLoginError, SharedSecret};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedKeyExchange {
    pub secret: Vec<u8>,
    pub challenge: Vec<u8>,
}

impl EncryptedKeyExchange {
    pub fn encrypt<R: TryCryptoRng + ?Sized>(
        public_key_der: &[u8],
        rng: &mut R,
        secret: &[u8; 16],
        challenge: &[u8; 4],
    ) -> Result<Self, RsaLoginError> {
        let public_key = PublicKey::from_public_key_der(public_key_der)
            .map_err(|_| RsaLoginError::InvalidPublicKey)?;
        let mut encrypt = |plaintext: &[u8]| {
            public_key
                .encrypt(rng, Pkcs1v15Encrypt, plaintext)
                .map_err(|_| RsaLoginError::EncryptionFailed)
        };
        Ok(Self {
            secret: encrypt(secret)?,
            challenge: encrypt(challenge)?,
        })
    }

    pub fn decrypt<R: TryCryptoRng + ?Sized>(
        &self,
        private_key: &PrivateKey,
        rng: &mut R,
        expected_challenge: &[u8; 4],
    ) -> Result<[u8; 16], RsaLoginError> {
        let challenge = private_key
            .pkcs1v15_decrypt_with_rng(rng, &self.challenge)
            .map_err(|_| RsaLoginError::DecryptionFailed)?;
        let secret = private_key
            .pkcs1v15_decrypt_with_rng(rng, &self.secret)
            .map_err(|_| RsaLoginError::DecryptionFailed)?;
        let len = secret.len();
        let secret: [u8; 16] = secret
            .try_into()
            .map_err(|_| RsaLoginError::SecretLength { len })?;
        if challenge != expected_challenge {
            return Err(RsaLoginError::ChallengeMismatch {
                secret: SharedSecret::new(secret),
            });
        }
        Ok(secret)
    }
}
