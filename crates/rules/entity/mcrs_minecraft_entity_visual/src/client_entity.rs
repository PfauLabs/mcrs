use mcrs_minecraft_entity_kind::{BabyScale, ClientMotion, EntitySize, UpdateInterval, has_kind};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::{Dimensions, Pose};
use uuid::Uuid;

use crate::synced_data::{KindData, SyncedData};

const INTERACTION_EYE_FACTOR: f32 = 0.85;

const BURIED_WARDEN_HEIGHT: f32 = 1.0;

#[cfg_attr(
    feature = "bevy",
    derive(bevy_ecs::component::Component),
    require(crate::tick_run::TickRun, crate::seat::KindTicks)
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientEntity {
    pub network_id: i32,
    pub uuid: Uuid,
    pub kind: EntityType,
}

impl ClientEntity {
    #[must_use]
    pub fn interpolation_length(&self, data: &SyncedData) -> u32 {
        if let KindData::TeleportDuration(ticks) = data.kind_data {
            return ticks.max(0).cast_unsigned();
        }
        if self.kind == EntityType::Interaction {
            return 0;
        }
        match UpdateInterval::of(self.kind) {
            UpdateInterval::Ticks(ticks) => ticks.get(),
            UpdateInterval::Never => 0,
        }
    }

    #[must_use]
    pub fn is_simulated(&self) -> bool {
        matches!(ClientMotion::of(self.kind), ClientMotion::Simulated(_))
    }

    #[must_use]
    pub fn dimensions(&self, data: &SyncedData) -> Option<Dimensions> {
        match data.kind_data {
            KindData::Marker(true) => return Some(Dimensions::fixed(0.0, 0.0)),
            KindData::Interaction { width, height, .. } => {
                return Some(Dimensions::fixed(width, height));
            }
            _ => {}
        }
        let dimensions = if self.kind == EntityType::Player {
            data.pose.player_dimensions()
        } else if has_kind(self.kind) {
            let size = EntitySize::of(self.kind);
            if let Some(buried) = buried_warden(self.kind, data.pose) {
                return Some(buried);
            }
            let scale = if data.baby {
                BabyScale::of(self.kind).0
            } else {
                1.0
            };
            Dimensions::scalable(size.width * scale, size.height * scale)
                .with_eye_height(size.eye_height * scale)
        } else {
            return None;
        };
        Some(dimensions.scaled(data.scale as f32))
    }

    #[must_use]
    pub fn eye_height(&self, data: &SyncedData) -> f64 {
        if let Some(height) = data.kind_data.interaction_point_height() {
            return f64::from(INTERACTION_EYE_FACTOR * height);
        }
        self.dimensions(data)
            .map_or(0.0, |dimensions| f64::from(dimensions.eye_height))
    }

    #[must_use]
    pub fn box_height(&self, data: &SyncedData) -> f64 {
        self.dimensions(data)
            .map_or(0.0, |dimensions| f64::from(dimensions.height))
    }
}

pub(crate) fn buried_warden(kind: EntityType, pose: Pose) -> Option<Dimensions> {
    (kind == EntityType::Warden && matches!(pose, Pose::Digging | Pose::Emerging))
        .then(|| Dimensions::fixed(EntitySize::of(kind).width, BURIED_WARDEN_HEIGHT))
}
