use bevy_ecs::component::Component;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_profile::Property;
use mcrs_minecraft_protocol::{Bounded, uuid};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSystemChatPacket;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_text::{Color, IntoText, RawText, Text};
use std::borrow::Cow;

#[derive(Debug, Clone, Component, serde::Serialize, serde::Deserialize)]
pub struct GameProfile {
    pub id: uuid::Uuid,
    pub username: String,
    pub properties: Vec<Property<String>>,
}

impl<'a> From<&'a GameProfile> for mcrs_minecraft_protocol::login::GameProfile<'a> {
    fn from(profile: &'a GameProfile) -> Self {
        let props: Vec<Property<&'a str>> = profile
            .properties
            .iter()
            .map(|p| Property {
                name: p.name.as_str(),
                value: p.value.as_str(),
                signature: p.signature.as_deref(),
            })
            .collect();

        Self {
            id: profile.id,
            username: Bounded::from(profile.username.as_str()),
            properties: Cow::Owned(props),
        }
    }
}

#[must_use]
pub fn player_display_name(name: &str, uuid: uuid::Uuid) -> Text {
    name.to_owned()
        .into_text()
        .on_click_suggest_command(format!("/tell {name} "))
        .insertion(name.to_owned())
        .on_hover_show_entity(
            ResourceLocationBuf::from(EntityType::Player.location()),
            uuid,
            Some(name.to_owned().into_text()),
        )
}

#[must_use]
pub fn presence_packet(
    name: Text,
    key: &'static str,
) -> Option<ClientboundSystemChatPacket<'static>> {
    let text: Text = Text::translate(key, vec![name]).color(Color::YELLOW);
    Some(ClientboundSystemChatPacket {
        content: RawText::from_text(&text).ok()?,
        overlay: false,
    })
}
