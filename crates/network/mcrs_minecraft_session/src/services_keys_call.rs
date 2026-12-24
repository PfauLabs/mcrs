use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use std::fmt;

pub const DEFAULT_PUBLIC_KEYS_URL: &str = "https://api.minecraftservices.com/publickeys";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServicesKeysFailure {
    NotCompleted,
    Status(u16),
    Body,
}

impl fmt::Display for ServicesKeysFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotCompleted => formatter.write_str("the request did not complete"),
            Self::Status(status) => {
                write!(formatter, "the services answered with the status {status}")
            }
            Self::Body => formatter.write_str("the answer is not a list of public keys"),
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

pub(crate) fn read_player_certificate_keys(
    status: u16,
    body: &[u8],
) -> Result<Vec<Vec<u8>>, ServicesKeysFailure> {
    if status != 200 {
        return Err(ServicesKeysFailure::Status(status));
    }
    let body: PublicKeysBody =
        serde_json::from_slice(body).map_err(|_| ServicesKeysFailure::Body)?;
    body.player_certificate_keys
        .iter()
        .map(|entry| STANDARD.decode(&entry.public_key))
        .collect::<Result<_, _>>()
        .map_err(|_| ServicesKeysFailure::Body)
}
