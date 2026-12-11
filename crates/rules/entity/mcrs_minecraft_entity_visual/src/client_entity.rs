use mcrs_minecraft_entity::{ClientMotion, EntityTypeData};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::Dimensions;
use uuid::Uuid;

use crate::synced_data::SyncedData;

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

    #[must_use]
    pub fn dimensions(&self, data: &SyncedData) -> Option<Dimensions> {
        let dimensions = if self.kind == EntityType::Player {
            data.pose.player_dimensions()
        } else {
            let type_data = self.type_data()?;
            let size = if data.baby {
                type_data.baby_scale.unwrap_or(1.0)
            } else {
                1.0
            };
            Dimensions::scalable(type_data.width * size, type_data.height * size)
                .with_eye_height(type_data.eye_height * size)
        };
        Some(dimensions.scaled(data.scale as f32))
    }

    #[must_use]
    pub fn eye_height(&self, data: &SyncedData) -> f64 {
        self.dimensions(data)
            .map_or(0.0, |dimensions| f64::from(dimensions.eye_height))
    }

    #[must_use]
    pub fn box_height(&self, data: &SyncedData) -> f64 {
        self.dimensions(data)
            .map_or(0.0, |dimensions| f64::from(dimensions.height))
    }
}
