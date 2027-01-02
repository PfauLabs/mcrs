use bevy_ecs::component::Component;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::uuid;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_text::{ClickEvent, HoverEvent, Style, Text};
use mcrs_minecraft_wire::Bounded;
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
    Text::plain(name.to_owned()).styled(
        Style::new()
            .click(ClickEvent::SuggestCommand {
                command: format!("/tell {name} ").into(),
            })
            .insertion(name.to_owned())
            .hover(HoverEvent::ShowEntity {
                id: ResourceLocationBuf::from(EntityType::Player.location()),
                uuid,
                name: Some(Text::plain(name.to_owned())),
            }),
    )
}
