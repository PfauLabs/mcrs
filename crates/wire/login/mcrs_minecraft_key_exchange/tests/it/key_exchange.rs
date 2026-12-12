use mcrs_minecraft_key_exchange::{
    RotatingKeyPair, RsaExchange, X25519_SERVER_ID, X25519Exchange, X25519LoginError,
};
use mcrs_minecraft_login_rsa::{EncryptedKeyExchange, RsaLoginError, RsaServerKey};
use mcrs_minecraft_login_x25519::{KeySet, LoginParameters, PublicKey, X25519KeyPair};
use rand::SeedableRng;
use rand::rngs::StdRng;
use std::time::Duration;

const PERIOD: Duration = Duration::from_secs(60);
const PROTOCOL: u32 = 778;

fn rng() -> StdRng {
    StdRng::seed_from_u64(7)
}

fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

fn server_key_of(
    rotating: &mut RotatingKeyPair,
    rng: &mut StdRng,
    now: Duration,
    period: Duration,
) -> [u8; PublicKey::ENCODED_LEN] {
    X25519Exchange::begin(rotating, rng, now, period, PROTOCOL, "Steve")
        .key_data()
        .server_key
}

#[test]
fn the_server_key_follows_the_rotation_period() {
    let mut rng = rng();
    let mut rotating = RotatingKeyPair::new(&mut rng, seconds(0));
    let first = server_key_of(&mut rotating, &mut rng, seconds(10), PERIOD);
    assert_eq!(
        server_key_of(&mut rotating, &mut rng, seconds(60), PERIOD),
        first,
        "a login at exactly the period still uses the pair"
    );
    let second = server_key_of(&mut rotating, &mut rng, seconds(61), PERIOD);
    assert_ne!(second, first, "a login after the period gets a new pair");
    assert_eq!(
        server_key_of(&mut rotating, &mut rng, seconds(100), PERIOD),
        second,
        "the age counts from the new pair"
    );
    assert_eq!(
        server_key_of(&mut rotating, &mut rng, seconds(121), PERIOD),
        server_key_of(&mut rotating, &mut rng, seconds(121), PERIOD)
    );
}

#[test]
fn a_zero_period_gives_each_login_a_new_pair() {
    let mut rng = rng();
    let mut rotating = RotatingKeyPair::new(&mut rng, seconds(0));
    let first = server_key_of(&mut rotating, &mut rng, seconds(0), Duration::ZERO);
    let second = server_key_of(&mut rotating, &mut rng, seconds(0), Duration::ZERO);
    assert_ne!(first, second);
}

struct Client {
    pair: X25519KeyPair,
    key: [u8; PublicKey::ENCODED_LEN],
    signature: [u8; 32],
}

fn client_answer(rng: &mut StdRng, exchange: &X25519Exchange, name: &str) -> Option<Client> {
    let data = exchange.key_data();
    let server_key = PublicKey::decode(&data.server_key).ok()?;
    let pair = X25519KeyPair::generate(rng);
    let secret = pair.agree(&server_key).ok()?;
    let public = pair.public();
    let parameters = LoginParameters {
        protocol_version: PROTOCOL,
        salt: data.salt,
        authenticate: true,
        name_a: X25519_SERVER_ID,
        key_a: &server_key,
        name_b: name,
        key_b: &public,
    };
    let signature = KeySet::derive(&secret, &parameters).signature(&parameters);
    let key = public.encode();
    Some(Client {
        pair,
        key,
        signature,
    })
}

#[test]
fn a_login_keeps_its_pair_after_the_server_replaces_it() {
    let mut rng = rng();
    let mut rotating = RotatingKeyPair::new(&mut rng, seconds(0));
    let early = X25519Exchange::begin(
        &mut rotating,
        &mut rng,
        seconds(1),
        PERIOD,
        PROTOCOL,
        "Steve",
    );
    let answer = client_answer(&mut rng, &early, "Steve").expect("the client answers");
    let late = X25519Exchange::begin(
        &mut rotating,
        &mut rng,
        seconds(500),
        PERIOD,
        PROTOCOL,
        "Alex",
    );
    assert_ne!(early.key_data().server_key, late.key_data().server_key);
    assert_ne!(early.key_data().salt, late.key_data().salt);
    let established = early.finish(&answer.key, &answer.signature).unwrap();
    assert_eq!(established.server_hash.len(), 40);
    assert_ne!(
        established.keys.inbound.key(),
        established.keys.outbound.key()
    );
}

#[test]
fn the_server_refuses_a_bad_signature_and_a_bad_client_key() {
    let mut rng = rng();
    let mut rotating = RotatingKeyPair::new(&mut rng, seconds(0));
    let begin = |rotating: &mut RotatingKeyPair, rng: &mut StdRng| {
        X25519Exchange::begin(rotating, rng, seconds(1), PERIOD, PROTOCOL, "Steve")
    };

    let exchange = begin(&mut rotating, &mut rng);
    let answer = client_answer(&mut rng, &exchange, "Steve").expect("the client answers");
    let mut tampered = answer.signature;
    tampered[0] ^= 1;
    assert!(matches!(
        exchange.finish(&answer.key, &tampered),
        Err(X25519LoginError::Signature(_))
    ));

    let exchange = begin(&mut rotating, &mut rng);
    let answer = client_answer(&mut rng, &exchange, "Alex").expect("the client answers");
    assert!(
        matches!(
            exchange.finish(&answer.key, &answer.signature),
            Err(X25519LoginError::Signature(_))
        ),
        "a client that derived with another name"
    );

    let exchange = begin(&mut rotating, &mut rng);
    let answer = client_answer(&mut rng, &exchange, "Steve").expect("the client answers");
    let small_order = PublicKey::from_bytes([0; 32]).encode();
    assert!(matches!(
        exchange.finish(&small_order, &answer.signature),
        Err(X25519LoginError::Agreement(_))
    ));

    let exchange = begin(&mut rotating, &mut rng);
    let answer = client_answer(&mut rng, &exchange, "Steve").expect("the client answers");
    assert!(matches!(
        exchange.finish(&answer.key[..40], &answer.signature),
        Err(X25519LoginError::ClientKey(_))
    ));
    let _ = answer.pair;
}

#[test]
fn the_rsa_server_recovers_the_secret_and_refuses_a_wrong_challenge() {
    let mut rng = rng();
    let key = RsaServerKey::generate(&mut rng).unwrap();
    let secret = [9u8; 16];

    let exchange = RsaExchange::begin(&mut rng);
    let challenge = exchange.key_data().challenge;
    let encrypted =
        EncryptedKeyExchange::encrypt(key.public_der(), &mut rng, &secret, &challenge).unwrap();
    let established = exchange.finish(&key, &mut rng, &encrypted).unwrap();
    assert_eq!(established.keys.inbound.key(), &secret);
    assert_eq!(established.keys.outbound.iv(), &secret);
    assert!(established.server_hash.len() <= 41);

    let exchange = RsaExchange::begin(&mut rng);
    let mut wrong = exchange.key_data().challenge;
    wrong[0] ^= 1;
    let encrypted =
        EncryptedKeyExchange::encrypt(key.public_der(), &mut rng, &secret, &wrong).unwrap();
    let Err(RsaLoginError::ChallengeMismatch { secret: recovered }) =
        exchange.finish(&key, &mut rng, &encrypted)
    else {
        panic!("the challenge must not match");
    };
    assert_eq!(recovered.as_bytes(), &secret);
}
