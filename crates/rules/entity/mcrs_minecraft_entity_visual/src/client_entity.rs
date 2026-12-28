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
}

#[must_use]
pub fn is_simulated(kind: EntityType) -> bool {
    matches!(ClientMotion::of(kind), ClientMotion::Simulated(_))
}

impl SyncedData {
    #[must_use]
    pub fn interpolation_length(&self, kind: EntityType) -> u32 {
        if let KindData::TeleportDuration(ticks) = self.kind_data {
            return ticks.max(0).cast_unsigned();
        }
        if kind == EntityType::Interaction {
            return 0;
        }
        match UpdateInterval::of(kind) {
            UpdateInterval::Ticks(ticks) => ticks.get(),
            UpdateInterval::Never => 0,
        }
    }

    #[must_use]
    pub fn dimensions(&self, kind: EntityType) -> Option<Dimensions> {
        match self.kind_data {
            KindData::Marker(true) => return Some(Dimensions::fixed(0.0, 0.0)),
            KindData::Interaction { width, height, .. } => {
                return Some(Dimensions::fixed(width, height));
            }
            _ => {}
        }
        let dimensions = if kind == EntityType::Player {
            self.pose.player_dimensions()
        } else if has_kind(kind) {
            let size = EntitySize::of(kind);
            if let Some(buried) = buried_warden(kind, self.pose) {
                return Some(buried);
            }
            let scale = if self.baby {
                BabyScale::of(kind).0
            } else {
                1.0
            };
            Dimensions::scalable(size.width * scale, size.height * scale)
                .with_eye_height(size.eye_height * scale)
        } else {
            return None;
        };
        Some(dimensions.scaled(self.scale as f32))
    }

    #[must_use]
    pub fn eye_height(&self, kind: EntityType) -> f64 {
        if let Some(height) = self.kind_data.interaction_point_height() {
            return f64::from(INTERACTION_EYE_FACTOR * height);
        }
        self.dimensions(kind)
            .map_or(0.0, |dimensions| f64::from(dimensions.eye_height))
    }

    #[must_use]
    pub fn box_height(&self, kind: EntityType) -> f64 {
        self.dimensions(kind)
            .map_or(0.0, |dimensions| f64::from(dimensions.height))
    }
}

pub(crate) fn buried_warden(kind: EntityType, pose: Pose) -> Option<Dimensions> {
    (kind == EntityType::Warden && matches!(pose, Pose::Digging | Pose::Emerging))
        .then(|| Dimensions::fixed(EntitySize::of(kind).width, BURIED_WARDEN_HEIGHT))
}
