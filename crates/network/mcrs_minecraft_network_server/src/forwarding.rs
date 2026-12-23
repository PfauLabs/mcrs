pub(crate) mod bungeecord;
pub(crate) mod guard_tokens;
pub(crate) mod secret;

use mcrs_minecraft_profile::Property;
use mcrs_minecraft_protocol::uuid::Uuid;

use crate::forwarding::bungeecord::BungeeCordTrust;
use crate::forwarding::secret::ForwardingSecret;

#[derive(Clone, Debug)]
pub enum Forwarding {
    Velocity(ForwardingSecret),
    BungeeCord(BungeeCordTrust),
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct ForwardedIdentity {
    pub id: Uuid,
    pub properties: Vec<Property>,
}
