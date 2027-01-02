use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_engine_channel::SourceMob;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{CustomName, Tags};
use mcrs_minecraft_item::ItemHoverMap;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_text::{HoverEvent, Style, Text};

#[derive(Clone, Copy, Debug)]
pub struct EntitySnapshot<'a> {
    pub entity: Entity,
    pub id: EntityId,
    pub key: EntityUuid,
    pub transform: &'a Transform,
    pub turns: bool,
    pub health: Option<&'a HealthState>,
    pub dying: bool,
    pub entity_type: EntityType,
    pub size: Dimensions,
    pub still: bool,
    pub custom_name: Option<&'a CustomName>,
    pub mob: bool,
    pub tags: Option<&'a Tags>,
}

impl<'a> EntitySnapshot<'a> {
    pub fn position(&self) -> DVec3 {
        self.transform.translation
    }

    pub fn look(&self) -> Look {
        if self.turns {
            self.transform.rotation.into()
        } else {
            Look::default()
        }
    }

    pub fn source(&self) -> SourceMob {
        SourceMob {
            entity: self.entity,
            id: self.id,
        }
    }

    pub fn alive(&self) -> bool {
        !self.dying
    }

    pub fn uuid(&self) -> Uuid {
        self.key.0
    }

    pub fn custom_name(&self) -> Option<&'a mcrs_minecraft_item::Text<Named>> {
        self.custom_name.and_then(|name| name.0.as_ref())
    }

    pub fn tags(&self) -> &'a [String] {
        self.tags.map_or(&[], |tags| tags.0.as_slice())
    }

    pub fn display_name(&self) -> Text {
        let custom_name = self
            .custom_name()
            .and_then(|name| name.map(&ItemHoverMap).ok());
        display_name(self.entity_type, self.uuid(), custom_name)
    }
}

pub fn display_name(entity_type: EntityType, uuid: Uuid, custom_name: Option<Text>) -> Text {
    let location = entity_type.location();
    let key = format!("entity.{}.{}", location.namespace(), location.path());
    let type_name = Text::translate(key, vec![]);
    let name = custom_name.unwrap_or(type_name);
    name.clone()
        .styled(Style::new().insertion(uuid.hyphenated().to_string()).hover(
            HoverEvent::ShowEntity {
                id: ResourceLocationBuf::from(location),
                uuid,
                name: Some(name),
            },
        ))
}
