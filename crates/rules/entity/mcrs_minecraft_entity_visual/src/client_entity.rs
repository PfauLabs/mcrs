use mcrs_minecraft_entity::{ClientMotion, EntityTypeData};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use uuid::Uuid;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientEntity {
    pub network_id: i32,
    pub uuid: Uuid,
    pub kind: EntityType,
}

impl ClientEntity {
    #[must_use]
    pub fn type_data(&self) -> Option<&'static EntityTypeData> {
        EntityTypeData::of(self.kind)
    }

    #[must_use]
    pub fn update_interval(&self) -> u32 {
        self.type_data()
            .map_or(EntityTypeData::DEFAULT_UPDATE_INTERVAL, |data| {
                data.update_interval
            })
    }

    #[must_use]
    pub fn is_simulated(&self) -> bool {
        self.type_data()
            .is_some_and(|data| matches!(data.client_motion, ClientMotion::Simulated(_)))
    }
}
