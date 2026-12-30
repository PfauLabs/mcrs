use bevy_ecs::component::Component;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::{Bounded, uuid};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_text::{IntoText, Text};
use std::borrow::Cow;

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnlineMode(pub bool);

#[derive(Debug, Clone, PartialEq, Eq, Component)]
#[component(storage = "SparseSet")]
pub struct GameProfile {
    pub id: uuid::Uuid,
    pub username: String,
    pub properties: ProfileProperties,
}

impl<'a> From<&'a GameProfile> for mcrs_minecraft_protocol::login::GameProfile<'a> {
    fn from(profile: &'a GameProfile) -> Self {
        Self {
            id: profile.id,
            username: Bounded::from(profile.username.as_str()),
            properties: Cow::Owned(profile.properties.iter().collect()),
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
