use bevy_ecs::resource::Resource;
use mcrs_minecraft_network_server::Forwarding;

#[derive(Resource, Clone, Debug, Default)]
pub enum LoginMode {
    #[default]
    Online,
    Offline,
    Forwarded(Forwarding),
}

impl LoginMode {
    pub(crate) fn forwarding(&self) -> Option<&Forwarding> {
        match self {
            Self::Forwarded(forwarding) => Some(forwarding),
            Self::Online | Self::Offline => None,
        }
    }
}
