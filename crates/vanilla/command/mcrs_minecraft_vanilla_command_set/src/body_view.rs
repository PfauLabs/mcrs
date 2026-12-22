use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_engine_channel::SourceMob;
use mcrs_minecraft_engine_entity_data::CustomName;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item::ItemHoverMap;
use mcrs_minecraft_motion_state::{BodyState, OrientationState};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_text::{IntoText, Text};

#[derive(Clone, Copy, Debug)]
pub struct BodyView<'a> {
    pub entity: Entity,
    pub id: EntityId,
    pub key: EntityUuid,
    pub body: &'a BodyState,
    pub orientation: Option<&'a OrientationState>,
    pub health: Option<&'a HealthState>,
    pub dying: bool,
    pub entity_type: EntityType,
    pub size: EntitySize,
    pub living_kind: bool,
    pub custom_name: Option<&'a CustomName>,
    pub mob: Option<&'a Mob>,
}

impl<'a> BodyView<'a> {
    pub fn position(&self) -> DVec3 {
        self.body.position
    }

    pub fn look(&self) -> Look {
        self.orientation
            .map_or_else(Look::default, |orientation| Look {
                yaw: orientation.yaw,
                pitch: orientation.pitch,
            })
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
        self.mob.map_or(&[], |mob| mob.tags.as_slice())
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
        .insertion(uuid.hyphenated().to_string())
        .on_hover_show_entity(ResourceLocationBuf::from(location), uuid, Some(name))
}
