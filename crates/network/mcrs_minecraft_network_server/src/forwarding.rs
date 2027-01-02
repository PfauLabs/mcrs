use std::net::IpAddr;

use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::Text;

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct ForwardedIdentity {
    pub id: Uuid,
    pub properties: ProfileProperties,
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
            Self::NoPayload => Text::plain("This server requires you to connect with Velocity."),
            Self::NoForwardedData => {
                Text::plain("This server requires you to connect with BungeeCord.")
            }
            Self::Unverified => Text::plain("Unable to verify player details"),
            Self::UnsupportedVersion => Text::plain("Unsupported forwarding version"),
            Self::Malformed => Text::plain("Malformed player details"),
        }
    }
}
