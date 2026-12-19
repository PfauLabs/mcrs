use crate::loopback_ops::is_loopback;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_profile::offline_player_uuid;
use mcrs_minecraft_protocol::uuid;
use std::net::IpAddr;

#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct SingleplayerProfile {
    pub name: String,
    pub id: uuid::Uuid,
}

impl SingleplayerProfile {
    pub(crate) fn is_claimed_by(&self, username: &str, peer: IpAddr) -> bool {
        is_loopback(peer) && self.name.eq_ignore_ascii_case(username)
    }
}

pub(crate) fn hello_profile(
    username: &str,
    host: Option<&SingleplayerProfile>,
    peer: IpAddr,
) -> GameProfile {
    let (id, username) = match host {
        Some(host) if host.is_claimed_by(username, peer) => (host.id, host.name.clone()),
        _ => (offline_player_uuid(username), username.to_owned()),
    };
    GameProfile {
        id,
        username,
        properties: Vec::new(),
    }
}
