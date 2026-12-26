use crate::loopback_ops::is_loopback;
use mcrs_minecraft_engine_shared::{GameProfile, WorldHost};
use mcrs_minecraft_network::Peer;
use mcrs_minecraft_profile::{ProfileProperties, offline_player_uuid};
use mcrs_minecraft_text::Text;

pub(crate) fn claims_host(host: &WorldHost, username: &str, peer: Peer) -> bool {
    is_loopback(peer) && host.name.eq_ignore_ascii_case(username)
}

pub(crate) fn hello_profile(
    username: &str,
    host: Option<&WorldHost>,
    peer: Peer,
) -> Result<GameProfile, Text> {
    let (id, username) = match host {
        Some(host) if claims_host(host, username, peer) => (host.id, host.name.clone()),
        Some(host) if host.name.eq_ignore_ascii_case(username) => {
            tracing::info!(name = %username, "login refused: a remote peer claims the host");
            return Err(unverified_reason());
        }
        _ => (offline_player_uuid(username), username.to_owned()),
    };
    Ok(GameProfile {
        id,
        username,
        properties: ProfileProperties::default(),
    })
}

pub(crate) fn unverified_reason() -> Text {
    Text::translate("multiplayer.disconnect.unverified_username", Vec::new())
}
