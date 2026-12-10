#![cfg(test)]

use std::collections::HashMap;
use std::sync::LazyLock;

use mcrs_minecraft_login_x25519::{
    AgreedSecret, AgreementError, KeyDecodeError, KeySet, LoginParameters, PublicKey,
    SignatureMismatch, X25519KeyPair,
};

static FIXTURE: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    include_str!("key_exchange.txt")
        .lines()
        .filter_map(|line| line.split_once(" = "))
        .collect()
});

fn text(name: &str) -> &'static str {
    FIXTURE[name]
}

fn bytes<const LEN: usize>(name: &str) -> [u8; LEN] {
    let digits = text(name).as_bytes();
    let values: Vec<u8> = digits
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    values.try_into().unwrap()
}

struct Exchange {
    key_a: PublicKey,
    key_b: PublicKey,
    pair_b: X25519KeyPair,
    secret: AgreedSecret,
}

fn exchange() -> Exchange {
    let pair_a = X25519KeyPair::from_secret_bytes(bytes("private_key_a"));
    let pair_b = X25519KeyPair::from_secret_bytes(bytes("private_key_b"));
    let key_a = pair_a.public().clone();
    let key_b = pair_b.public().clone();
    let secret = pair_a.agree(&key_b).unwrap();
    Exchange {
        key_a,
        key_b,
        pair_b,
        secret,
    }
}

fn parameters(exchange: &Exchange, authenticate: bool) -> LoginParameters<'_> {
    LoginParameters {
        protocol_version: text("protocol_version").parse().unwrap(),
        salt: i64::from_be_bytes(bytes("salt")),
        authenticate,
        name_a: text("name_a"),
        key_a: &exchange.key_a,
        name_b: text("name_b"),
        key_b: &exchange.key_b,
    }
}

#[test]
fn keys_encode_and_both_sides_agree() {
    let exchange = exchange();
    assert_eq!(exchange.key_a.encode(), bytes::<44>("encoded_key_a"));
    assert_eq!(exchange.key_b.encode(), bytes::<44>("encoded_key_b"));
    let from_b = exchange.pair_b.agree(&exchange.key_a).unwrap();
    let parameters = parameters(&exchange, true);
    let signature =
        |secret: &AgreedSecret| KeySet::derive(secret, &parameters).signature(&parameters);
    assert_eq!(signature(&from_b), signature(&exchange.secret));
}

#[test]
fn derives_the_key_set_and_the_signature() {
    let exchange = exchange();
    let parameters = parameters(&exchange, true);
    let keys = KeySet::derive(&exchange.secret, &parameters);
    assert_eq!(keys.stream_key_a_to_b, bytes::<16>("stream_key_a_to_b"));
    assert_eq!(keys.stream_key_b_to_a, bytes::<16>("stream_key_b_to_a"));
    assert_eq!(keys.authentication_key, bytes::<32>("authentication_key"));
    assert_eq!(keys.integrity_key, bytes::<32>("integrity_key"));
    let signature = keys.signature(&parameters);
    assert_eq!(signature, bytes::<32>("signature"));
    assert_eq!(
        keys.authentication_digest(&parameters),
        text("authentication_digest")
    );
}

#[test]
fn derives_the_initial_vectors_from_the_signature() {
    let exchange = exchange();
    let parameters = parameters(&exchange, true);
    let keys = KeySet::derive(&exchange.secret, &parameters);
    let streams = keys.stream_keys(&bytes("signature"));
    assert_eq!(streams.server_to_client.key, keys.stream_key_a_to_b);
    assert_eq!(
        streams.server_to_client.iv,
        bytes::<16>("initial_vector_server_to_client")
    );
    assert_eq!(streams.client_to_server.key, keys.stream_key_b_to_a);
    assert_eq!(
        streams.client_to_server.iv,
        bytes::<16>("initial_vector_client_to_server")
    );
}

#[test]
fn verifies_only_the_exact_signature() {
    let exchange = exchange();
    let keys = KeySet::derive(&exchange.secret, &parameters(&exchange, true));
    let signature: [u8; 32] = bytes("signature");
    assert_eq!(
        keys.verify_signature(&parameters(&exchange, true), &signature),
        Ok(())
    );
    assert_eq!(
        keys.verify_signature(&parameters(&exchange, false), &signature),
        Err(SignatureMismatch)
    );
    assert_eq!(
        keys.verify_signature(&parameters(&exchange, true), &signature[..31]),
        Err(SignatureMismatch)
    );
}

#[test]
fn decodes_the_accepted_key_forms() {
    let exchange = exchange();
    let plain = bytes::<44>("encoded_key_a");
    assert_eq!(PublicKey::decode(&plain), Ok(exchange.key_a.clone()));
    let mut with_null = vec![
        0x30, 0x2c, 0x30, 0x07, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x05, 0x00,
    ];
    with_null.extend_from_slice(&[0x03, 0x21, 0x00]);
    with_null.extend_from_slice(exchange.key_a.as_bytes());
    assert_eq!(PublicKey::decode(&with_null), Ok(exchange.key_a.clone()));
}

#[test]
fn rejects_bad_keys() {
    let plain = bytes::<44>("encoded_key_a");
    let mut trailing = plain.to_vec();
    trailing.push(0);
    let mut x448 = vec![
        0x30, 0x42, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6f, 0x03, 0x39, 0x00,
    ];
    x448.extend_from_slice(&[7; 56]);
    let cases: [(&[u8], KeyDecodeError); 5] = [
        (&plain[..43], KeyDecodeError::Malformed),
        (&trailing, KeyDecodeError::Malformed),
        (&x448, KeyDecodeError::NotX25519),
        (&[0; 385], KeyDecodeError::TooLong { len: 385 }),
        (&[], KeyDecodeError::Malformed),
    ];
    for (input, expected) in cases {
        assert_eq!(PublicKey::decode(input), Err(expected));
    }
}

#[test]
fn rejects_a_key_of_small_order() {
    let zero = PublicKey::from_bytes([0; 32]);
    assert!(matches!(
        X25519KeyPair::from_secret_bytes(bytes("private_key_a")).agree(&zero),
        Err(AgreementError::ZeroSecret)
    );
}
