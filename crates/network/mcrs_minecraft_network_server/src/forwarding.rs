use std::net::IpAddr;

use mcrs_minecraft_profile::Property;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::Text;

use crate::bungeecord::BungeeCordTrust;
use crate::velocity::ForwardingSecret;

#[derive(Clone, Debug)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwardedPlayer {
    pub address: IpAddr,
    pub name: String,
    pub identity: ForwardedIdentity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForwardingRefusal {
    UnexpectedAnswer,
    NoPayload,
    NoForwardedData,
    Unverified,
    UnsupportedVersion,
    Malformed,
}

impl ForwardingRefusal {
    #[must_use]
    pub fn reason(self) -> Text {
        match self {
            Self::UnexpectedAnswer => Text::translate(
                "multiplayer.disconnect.unexpected_query_response",
                Vec::new(),
            ),
            Self::NoPayload => Text::text("This server requires you to connect with Velocity."),
            Self::NoForwardedData => {
                Text::text("This server requires you to connect with BungeeCord.")
            }
            Self::Unverified => Text::text("Unable to verify player details"),
            Self::UnsupportedVersion => Text::text("Unsupported forwarding version"),
            Self::Malformed => Text::text("Malformed player details"),
        }
    }
}
