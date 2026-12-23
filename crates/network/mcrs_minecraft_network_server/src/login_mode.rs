use crate::forwarding::Forwarding;

#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub enum LoginMode {
    #[default]
    Online,
    Offline,
    Forwarded(Forwarding),
}

impl LoginMode {
    #[must_use]
    pub fn forwarding(&self) -> Option<&Forwarding> {
        match self {
            Self::Forwarded(forwarding) => Some(forwarding),
            Self::Online | Self::Offline => None,
        }
    }
}
