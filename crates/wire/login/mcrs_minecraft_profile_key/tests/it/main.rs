use mcrs_minecraft_profile_key::{ProfilePublicKey, ServicesKeys};
use rsa::pkcs8::EncodePublicKey;
use rsa::{Pkcs1v15Sign, PrivateKey};
use sha1::{Digest, Sha1};

fn key_pair() -> Option<(PrivateKey, Vec<u8>)> {
    let private = PrivateKey::new(&mut rand::rng(), 1024).ok()?;
    let der = private.to_public_key().to_public_key_der().ok()?;
    Some((private, der.into_vec()))
}

#[test]
fn a_key_signature_holds_only_for_the_signed_player_expiry_and_key() {
    let (services, services_der) = key_pair().unwrap();
    let profile = ProfilePublicKey::try_from(key_pair().unwrap().1.as_slice()).unwrap();
    let other = ProfilePublicKey::try_from(key_pair().unwrap().1.as_slice()).unwrap();
    let player = [7; 16];
    let expires_at = 1_800_000_000_000_i64;
    let mut payload = player.to_vec();
    payload.extend_from_slice(&expires_at.to_be_bytes());
    payload.extend_from_slice(profile.der());
    let signature = services
        .sign(Pkcs1v15Sign::new::<Sha1>(), &Sha1::digest(&payload))
        .unwrap();
    let keys = ServicesKeys::from_der([services_der]);

    for (name, player, expires_at, key, valid) in [
        ("as signed", player, expires_at, &profile, true),
        ("another player", [8; 16], expires_at, &profile, false),
        ("another expiry", player, expires_at + 1, &profile, false),
        ("another key", player, expires_at, &other, false),
    ] {
        assert_eq!(
            keys.verify(player, expires_at, key, &signature),
            valid,
            "{name}"
        );
    }
}
