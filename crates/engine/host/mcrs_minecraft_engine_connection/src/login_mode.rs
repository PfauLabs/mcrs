use bevy_ecs::resource::Resource;
use mcrs_minecraft_network_server::{BungeeCordTrust, ForwardingSecret};

#[derive(Resource, Clone, Debug, Default)]
pub enum LoginMode {
    #[default]
    Online,
    Offline,
    Velocity(ForwardingSecret),
    BungeeCord(BungeeCordTrust),
}

impl LoginMode {
    pub(crate) fn bungeecord(&self) -> Option<&BungeeCordTrust> {
        match self {
            Self::BungeeCord(trust) => Some(trust),
            Self::Online | Self::Offline | Self::Velocity(_) => None,
        }
    }
}
