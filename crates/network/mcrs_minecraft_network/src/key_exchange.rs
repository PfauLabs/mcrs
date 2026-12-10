use crate::cipher_keys::CipherKeys;
use mcrs_minecraft_login_rsa::{EncryptedKeyExchange, RsaLoginError, server_hash};
use mcrs_minecraft_login_x25519::{
    AgreedSecret, AgreementError, KeyDecodeError, KeySet, LoginParameters, PublicKey,
    SignatureMismatch,
};
use rand::CryptoRng;
use rsa::PrivateKey;
use rsa::pkcs8::EncodePublicKey;
use std::error::Error;
use std::fmt;
use std::time::Duration;

pub const X25519_SERVER_ID: &str = "server";
pub const RSA_SERVER_ID: &str = "";
const RSA_KEY_BITS: usize = 1024;

#[derive(Clone)]
pub struct X25519KeyPair {
    scalar: [u8; 32],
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
        let mut scalar = [0; 32];
        rng.fill_bytes(&mut scalar);
        Self {
            scalar,
            public: PublicKey::from_scalar(&scalar),
        }
    }

    #[must_use]
    pub const fn public(&self) -> &PublicKey {
        &self.public
    }

    pub fn agree(&self, peer: &PublicKey) -> Result<AgreedSecret, AgreementError> {
        AgreedSecret::agree(&self.scalar, peer)
    }
}

#[derive(Debug, Clone)]
pub struct RotatingKeyPair {
    current: X25519KeyPair,
    made_at: Duration,
}

impl RotatingKeyPair {
    pub fn new<R: CryptoRng + ?Sized>(rng: &mut R, now: Duration) -> Self {
        Self {
            current: X25519KeyPair::generate(rng),
            made_at: now,
        }
    }

    pub fn for_login<R: CryptoRng + ?Sized>(
        &mut self,
        rng: &mut R,
        now: Duration,
        period: Duration,
    ) -> X25519KeyPair {
        let age = now.saturating_sub(self.made_at);
        if period.is_zero() || age > period {
            *self = Self::new(rng, now);
        }
        self.current.clone()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum X25519LoginError {
    ClientKey(KeyDecodeError),
    Agreement(AgreementError),
    Signature(SignatureMismatch),
}

impl fmt::Display for X25519LoginError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ClientKey(error) => write!(formatter, "the client key is not usable: {error}"),
            Self::Agreement(error) => write!(formatter, "the key agreement failed: {error}"),
            Self::Signature(error) => write!(formatter, "the signature check failed: {error}"),
        }
    }
}

impl Error for X25519LoginError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EstablishedKeys {
    pub keys: CipherKeys,
    pub server_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct X25519KeyData {
    pub salt: i64,
    pub server_key: [u8; PublicKey::ENCODED_LEN],
}

#[derive(Debug)]
pub struct X25519Exchange {
    key_pair: X25519KeyPair,
    salt: i64,
    protocol_version: u32,
    name: String,
}

impl X25519Exchange {
    pub fn begin<R: CryptoRng + ?Sized>(
        rotating: &mut RotatingKeyPair,
        rng: &mut R,
        now: Duration,
        period: Duration,
        protocol_version: u32,
        name: &str,
    ) -> Self {
        let key_pair = rotating.for_login(rng, now, period);
        Self {
            key_pair,
            salt: rng.next_u64().cast_signed(),
            protocol_version,
            name: name.to_owned(),
        }
    }

    #[must_use]
    pub fn key_data(&self) -> X25519KeyData {
        X25519KeyData {
            salt: self.salt,
            server_key: self.key_pair.public.encode(),
        }
    }

    pub fn finish(
        self,
        client_key: &[u8],
        signature: &[u8],
    ) -> Result<EstablishedKeys, X25519LoginError> {
        let client_key = PublicKey::decode(client_key).map_err(X25519LoginError::ClientKey)?;
        let secret = self
            .key_pair
            .agree(&client_key)
            .map_err(X25519LoginError::Agreement)?;
        let parameters = LoginParameters {
            protocol_version: self.protocol_version,
            salt: self.salt,
            authenticate: true,
            name_a: X25519_SERVER_ID,
            key_a: &self.key_pair.public,
            name_b: &self.name,
            key_b: &client_key,
        };
        let key_set = KeySet::derive(&secret, &parameters);
        key_set
            .verify_signature(&parameters, signature)
            .map_err(X25519LoginError::Signature)?;
        let signature: [u8; 32] = signature
            .try_into()
            .map_err(|_| X25519LoginError::Signature(SignatureMismatch))?;
        let pair = key_set.stream_keys(&signature);
        Ok(EstablishedKeys {
            keys: CipherKeys {
                inbound: pair.client_to_server,
                outbound: pair.server_to_client,
            },
            server_hash: key_set.authentication_digest(&parameters),
        })
    }
}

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
    #[must_use]
    pub fn generate<R: CryptoRng + ?Sized>(rng: &mut R) -> Option<Self> {
        let private = PrivateKey::new(rng, RSA_KEY_BITS).ok()?;
        let public_der = private.to_public_key().to_public_key_der().ok()?.into_vec();
        Some(Self {
            private,
            public_der,
        })
    }

    #[must_use]
    pub fn public_der(&self) -> &[u8] {
        &self.public_der
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsaKeyData {
    pub challenge: [u8; 4],
}

#[derive(Debug)]
pub struct RsaExchange {
    challenge: [u8; 4],
}

impl RsaExchange {
    pub fn begin<R: CryptoRng + ?Sized>(rng: &mut R) -> Self {
        let mut challenge = [0; 4];
        rng.fill_bytes(&mut challenge);
        Self { challenge }
    }

    #[must_use]
    pub const fn key_data(&self) -> RsaKeyData {
        RsaKeyData {
            challenge: self.challenge,
        }
    }

    pub fn finish<R: CryptoRng + ?Sized>(
        self,
        key: &RsaServerKey,
        rng: &mut R,
        encrypted: &EncryptedKeyExchange,
    ) -> Result<EstablishedKeys, RsaLoginError> {
        let secret = encrypted.decrypt(&key.private, rng, &self.challenge)?;
        let server_hash = server_hash(RSA_SERVER_ID, &secret, &key.public_der)?;
        Ok(EstablishedKeys {
            keys: CipherKeys::shared_secret(secret),
            server_hash,
        })
    }
}
