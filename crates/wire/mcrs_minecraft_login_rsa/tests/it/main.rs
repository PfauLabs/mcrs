#![cfg(test)]

use std::sync::LazyLock;

use mcrs_minecraft_login_rsa::{EncryptedKeyExchange, RsaLoginError, server_hash};
use rsa::PrivateKey;
use rsa::pkcs8::EncodePublicKey;

struct ServerKey {
    private: PrivateKey,
    public_der: Vec<u8>,
}

static SERVER_KEY: LazyLock<ServerKey> = LazyLock::new(|| {
    let private = PrivateKey::new(&mut rand::rng(), 1024).unwrap();
    let public_der = private
        .to_public_key()
        .to_public_key_der()
        .unwrap()
        .into_vec();
    ServerKey {
        private,
        public_der,
    }
});

#[test]
fn hashes_as_a_signed_hexadecimal_number() {
    let cases = [
        ("Notch", "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48"),
        ("jeb_", "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1"),
        ("simon", "88e16a1019277b15d58faf0541e11910eb756f6"),
    ];
    for (name, expected) in cases {
        assert_eq!(server_hash(name, &[], &[]).unwrap(), expected, "{name}");
    }
}

#[test]
fn hash_covers_the_server_id_secret_and_key_in_order() {
    let joined = server_hash("", b"secretkey", &[]).unwrap();
    assert_eq!(server_hash("secret", b"key", &[]).unwrap(), joined);
    assert_eq!(server_hash("", b"secret", b"key").unwrap(), joined);
}

#[test]
fn rejects_a_server_id_outside_latin_1() {
    assert!(matches!(
        server_hash("\u{0100}", &[], &[]),
        Err(RsaLoginError::ServerIdNotLatin1)
    ));
}

#[test]
fn the_server_decrypts_what_the_client_encrypts() {
    let key = &*SERVER_KEY;
    let secret = [7; 16];
    let challenge = [1, 2, 3, 4];
    let exchange =
        EncryptedKeyExchange::encrypt(&key.public_der, &mut rand::rng(), &secret, &challenge)
            .unwrap();
    assert_eq!(exchange.secret.len(), 128);
    assert_eq!(
        exchange
            .decrypt(&key.private, &mut rand::rng(), &challenge)
            .unwrap(),
        secret
    );
    let Err(RsaLoginError::ChallengeMismatch { secret: recovered }) =
        exchange.decrypt(&key.private, &mut rand::rng(), &[1, 2, 3, 5])
    else {
        panic!("the challenge must not match");
    };
    assert_eq!(recovered.as_bytes(), &secret);
}

#[test]
fn rejects_a_malformed_public_key() {
    let result = EncryptedKeyExchange::encrypt(&[1, 2, 3], &mut rand::rng(), &[0; 16], &[0; 4]);
    assert!(matches!(result, Err(RsaLoginError::InvalidPublicKey)));
}
