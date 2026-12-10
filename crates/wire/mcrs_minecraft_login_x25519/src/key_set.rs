use alloc::string::{String, ToString};
use core::array;
use core::fmt;

use hmac::{Hmac, Mac};
use mcrs_minecraft_cipher::StreamKey;
use sha2::Sha256;

use crate::hkdf;
use crate::initial_vectors::InitialVectors;
use crate::{AgreedSecret, LoginParameters, SignatureMismatch, StreamKeyPair, base32hex};

const SALT_SUFFIX: [u8; 24] = [
    0x2c, 0x57, 0xd3, 0x11, 0xd9, 0xda, 0xf2, 0x87, 0x73, 0x38, 0x2f, 0x89, 0x2c, 0x0a, 0x48, 0xfc,
    0x5e, 0x4a, 0xc3, 0x55, 0x53, 0x3c, 0x9a, 0x90,
];
const DIGEST_SEPARATOR: [u8; 1] = *b"+";
const DIGEST_LEN: usize = 25;

#[derive(Clone)]
pub struct KeySet {
    stream_key_a_to_b: [u8; 16],
    stream_key_b_to_a: [u8; 16],
    authentication_key: [u8; 32],
    integrity_key: [u8; 32],
}

impl fmt::Debug for KeySet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("KeySet").finish_non_exhaustive()
    }
}

impl KeySet {
    #[must_use]
    pub fn derive(secret: &AgreedSecret, parameters: &LoginParameters<'_>) -> Self {
        let pseudo_random_key = hkdf::extract(&salt(parameters.salt), secret.as_bytes());
        let protocol = parameters.protocol_version.to_string();
        let stream = |label: &[u8]| {
            hkdf::expand(
                &pseudo_random_key,
                &[
                    label,
                    b"a=",
                    parameters.name_a.as_bytes(),
                    b";b=",
                    parameters.name_b.as_bytes(),
                    b";protocol=",
                    protocol.as_bytes(),
                ],
            )
        };
        let authentication = |label: &[u8]| {
            hkdf::expand(
                &pseudo_random_key,
                &[
                    label,
                    b"a=",
                    parameters.name_a.as_bytes(),
                    b";b=",
                    parameters.name_b.as_bytes(),
                ],
            )
        };
        Self {
            stream_key_a_to_b: stream(b"a_to_b;"),
            stream_key_b_to_a: stream(b"b_to_a;"),
            authentication_key: authentication(b"authenticate;"),
            integrity_key: authentication(b"verify;"),
        }
    }

    #[must_use]
    pub fn signature(&self, parameters: &LoginParameters<'_>) -> [u8; 32] {
        self.signature_mac(parameters)
            .finalize()
            .into_bytes()
            .into()
    }

    pub fn verify_signature(
        &self,
        parameters: &LoginParameters<'_>,
        signature: &[u8],
    ) -> Result<(), SignatureMismatch> {
        self.signature_mac(parameters)
            .verify_slice(signature)
            .map_err(|_| SignatureMismatch)
    }

    #[must_use]
    pub fn stream_keys(&self, signature: &[u8; 32]) -> StreamKeyPair {
        let vectors = InitialVectors::from_signature(signature);
        StreamKeyPair {
            server_to_client: StreamKey::new(self.stream_key_a_to_b, vectors.server_to_client),
            client_to_server: StreamKey::new(self.stream_key_b_to_a, vectors.client_to_server),
        }
    }

    #[must_use]
    pub fn authentication_digest(&self, parameters: &LoginParameters<'_>) -> String {
        let mut mac = hkdf::mac(&self.authentication_key);
        mac.update(&parameters.key_a.encode());
        mac.update(&DIGEST_SEPARATOR);
        mac.update(&parameters.key_b.encode());
        let tag: [u8; 32] = mac.finalize().into_bytes().into();
        let kept: [u8; DIGEST_LEN] =
            array::from_fn(|index| tag.get(index).copied().unwrap_or_default());
        base32hex::encode_upper(&kept)
    }

    fn signature_mac(&self, parameters: &LoginParameters<'_>) -> Hmac<Sha256> {
        let authenticate = if parameters.authenticate { 1 } else { 2 };
        let mut mac = hkdf::mac(&self.integrity_key);
        mac.update(&parameters.protocol_version.to_be_bytes());
        mac.update(&DIGEST_SEPARATOR);
        mac.update(&parameters.salt.to_be_bytes());
        mac.update(&DIGEST_SEPARATOR);
        mac.update(&[authenticate]);
        mac.update(&DIGEST_SEPARATOR);
        mac.update(parameters.name_a.as_bytes());
        mac.update(&DIGEST_SEPARATOR);
        mac.update(&parameters.key_a.encode());
        mac.update(&DIGEST_SEPARATOR);
        mac.update(parameters.name_b.as_bytes());
        mac.update(&DIGEST_SEPARATOR);
        mac.update(&parameters.key_b.encode());
        mac
    }
}

fn salt(salt: i64) -> [u8; 32] {
    let bytes = salt.to_be_bytes();
    let mut joined = bytes.iter().chain(&SALT_SUFFIX);
    array::from_fn(|_| joined.next().copied().unwrap_or_default())
}
