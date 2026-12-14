use alloc::string::{String, ToString};
use core::array;
use core::error::Error;
use core::fmt;
use core::num::NonZeroUsize;

use hmac::digest::KeyInit;
use hmac::{Hmac, Mac};
use mcrs_minecraft_cipher::StreamKey;
use mcrs_minecraft_numeric::Divisor;
use sha2::Sha256;

use crate::{AgreedSecret, PublicKey};

const SALT_SUFFIX: [u8; 24] = [
    0x2c, 0x57, 0xd3, 0x11, 0xd9, 0xda, 0xf2, 0x87, 0x73, 0x38, 0x2f, 0x89, 0x2c, 0x0a, 0x48, 0xfc,
    0x5e, 0x4a, 0xc3, 0x55, 0x53, 0x3c, 0x9a, 0x90,
];
const DIGEST_SEPARATOR: [u8; 1] = *b"+";
const DIGEST_LEN: usize = 25;

#[derive(Debug, Clone, Copy)]
pub struct LoginParameters<'a> {
    pub protocol_version: u32,
    pub salt: i64,
    pub authenticate: bool,
    pub name_a: &'a str,
    pub key_a: &'a PublicKey,
    pub name_b: &'a str,
    pub key_b: &'a PublicKey,
}

#[derive(Debug, Clone)]
pub struct StreamKeyPair {
    pub server_to_client: StreamKey,
    pub client_to_server: StreamKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignatureMismatch;

impl fmt::Display for SignatureMismatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the signature does not match")
    }
}

impl Error for SignatureMismatch {}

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
        let pseudo_random_key = extract(&salt(parameters.salt), secret.as_bytes());
        let protocol = parameters.protocol_version.to_string();
        let stream = |label: &[u8]| {
            expand(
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
            expand(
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
        let mut mac = mac(&self.authentication_key);
        mac.update(&parameters.key_a.encode());
        mac.update(&DIGEST_SEPARATOR);
        mac.update(&parameters.key_b.encode());
        let tag: [u8; 32] = mac.finalize().into_bytes().into();
        let kept: [u8; DIGEST_LEN] =
            array::from_fn(|index| tag.get(index).copied().unwrap_or_default());
        encode_upper(&kept)
    }

    fn signature_mac(&self, parameters: &LoginParameters<'_>) -> Hmac<Sha256> {
        let authenticate = if parameters.authenticate { 1 } else { 2 };
        let mut mac = mac(&self.integrity_key);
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

const MULTIPLIER: u64 = 0x5DEECE66D;
const INCREMENT: u64 = 0xB;
const MASK: u64 = (1 << 48) - 1;

struct InitialVectors {
    server_to_client: [u8; 16],
    client_to_server: [u8; 16],
}

impl InitialVectors {
    fn from_signature(signature: &[u8; 32]) -> Self {
        let hash = signature.iter().fold(1_i32, |hash, byte| {
            hash.wrapping_mul(31).wrapping_add(i32::from(*byte as i8))
        });
        let mut state = (i64::from(hash) as u64 ^ MULTIPLIER) & MASK;
        let mut server_to_client = [0; 16];
        let mut client_to_server = [0; 16];
        fill(&mut state, &mut server_to_client);
        fill(&mut state, &mut client_to_server);
        Self {
            server_to_client,
            client_to_server,
        }
    }
}

fn fill(state: &mut u64, vector: &mut [u8; 16]) {
    for chunk in vector.as_chunks_mut::<4>().0 {
        *state = state.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT) & MASK;
        let word = (*state >> 16) as u32;
        for (slot, byte) in chunk.iter_mut().zip(word.to_le_bytes()) {
            *slot = byte;
        }
    }
}

fn mac(key: &[u8; 32]) -> Hmac<Sha256> {
    let mut block = [0; 64];
    for (slot, byte) in block.iter_mut().zip(key) {
        *slot = *byte;
    }
    Hmac::<Sha256>::new(&block.into())
}

fn extract(salt: &[u8; 32], input_key_material: &[u8; 32]) -> [u8; 32] {
    let mut extract = mac(salt);
    extract.update(input_key_material);
    extract.finalize().into_bytes().into()
}

fn expand<const LEN: usize>(pseudo_random_key: &[u8; 32], info: &[&[u8]]) -> [u8; LEN] {
    const { assert!(LEN <= 32, "one HMAC block gives at most 32 bytes") };
    let mut expand = mac(pseudo_random_key);
    for part in info {
        expand.update(part);
    }
    expand.update(&[1]);
    let block: [u8; 32] = expand.finalize().into_bytes().into();
    array::from_fn(|index| block.get(index).copied().unwrap_or_default())
}

const GROUP_BYTES: NonZeroUsize = NonZeroUsize::new(5).unwrap();
const GROUP_CHARACTERS: u32 = 8;

fn push_group(text: &mut String, group: &[u8; 5], used: u32) {
    let bits = group
        .iter()
        .fold(0_u64, |bits, byte| bits << 8 | u64::from(*byte));
    for position in 0..used {
        let shift = 5 * (GROUP_CHARACTERS - 1 - position);
        let digit = ((bits >> shift) & 31) as u8;
        text.push(char::from(base32hex_digit(digit)));
    }
}

const fn base32hex_digit(value: u8) -> u8 {
    let value = value & 0x1F;
    if value < 10 {
        b'0' + value
    } else {
        b'A' + value - 10
    }
}

fn encode_upper(bytes: &[u8]) -> String {
    let (groups, rest) = bytes.as_chunks::<5>();
    let mut text =
        String::with_capacity(Divisor::<NonZeroUsize>::new(GROUP_BYTES).div_ceil(bytes.len()) * 8);
    for group in groups {
        push_group(&mut text, group, GROUP_CHARACTERS);
    }
    let used = match rest.len() {
        1 => 2,
        2 => 4,
        3 => 5,
        4 => 7,
        _ => return text,
    };
    let mut padded = [0_u8; 5];
    for (slot, byte) in padded.iter_mut().zip(rest) {
        *slot = *byte;
    }
    push_group(&mut text, &padded, used);
    text
}
