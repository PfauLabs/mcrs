use crate::session::{NotCompleted, SessionAnswer};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use mcrs_minecraft_profile_key::ServicesKeys;
use serde::Deserialize;
use std::fmt;

pub const DEFAULT_PUBLIC_KEYS_URL: &str = "https://api.minecraftservices.com/publickeys";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServicesKeysAnswer {
    pub keys: ServicesKeys,
    pub unusable: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServicesKeysFailure {
    NotCompleted,
    Status(u16),
    Body,
    NoUsableKey,
}

impl fmt::Display for ServicesKeysFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotCompleted => formatter.write_str("the request did not complete"),
            Self::Status(status) => {
                write!(formatter, "the services answered with the status {status}")
            }
            Self::Body => formatter.write_str("the answer is not a list of public keys"),
            Self::NoUsableKey => formatter.write_str("the answer has no usable key"),
        }
    }
}

impl core::error::Error for ServicesKeysFailure {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PublicKeysBody {
    player_certificate_keys: Vec<PublicKeyEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PublicKeyEntry {
    public_key: String,
}

pub fn classify_services_keys(
    answer: Result<SessionAnswer<'_>, NotCompleted>,
) -> Result<ServicesKeysAnswer, ServicesKeysFailure> {
    let answer = answer.map_err(|_| ServicesKeysFailure::NotCompleted)?;
    if answer.status != 200 {
        return Err(ServicesKeysFailure::Status(answer.status));
    }
    let body: PublicKeysBody =
        serde_json::from_slice(answer.body).map_err(|_| ServicesKeysFailure::Body)?;
    let encodings = body
        .player_certificate_keys
        .iter()
        .filter_map(|entry| STANDARD.decode(&entry.public_key).ok());
    let keys = ServicesKeys::from_der(encodings).ok_or(ServicesKeysFailure::NoUsableKey)?;
    let unusable = body.player_certificate_keys.len() - keys.count();
    Ok(ServicesKeysAnswer { keys, unusable })
}
