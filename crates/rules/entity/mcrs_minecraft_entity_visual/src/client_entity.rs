use mcrs_minecraft_entity_kind::{ClientMotion, EntitySize, UpdateInterval, is_living};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::Dimensions;
use uuid::Uuid;

use crate::seat::{buried_warden, is_boat_or_minecart};
use crate::synced_data::{BodyData, SyncedData};

const INTERACTION_EYE_FACTOR: f32 = 0.85;
const FIXED_INTERPOLATION_TICKS: u32 = 3;

#[cfg_attr(
    feature = "bevy",
    derive(bevy_ecs::component::Component),
    require(crate::tick_run::TickRun, crate::seat::BodyTicks)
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
        if let BodyData::TeleportDuration(ticks) = data.body {
            return ticks.max(0).cast_unsigned();
        }
        match self.kind {
            EntityType::Player | EntityType::FishingBobber => FIXED_INTERPOLATION_TICKS,
            EntityType::Shulker => 0,
            kind if is_boat_or_minecart(kind) => FIXED_INTERPOLATION_TICKS,
            kind if is_living(kind) => match UpdateInterval::of(kind) {
                UpdateInterval::Ticks(ticks) => ticks.get(),
                UpdateInterval::Never => 0,
            },
            _ => 0,
        }
    }

    #[must_use]
    pub fn is_simulated(&self) -> bool {
        matches!(ClientMotion::of(self.kind), ClientMotion::Simulated(_))
    }

    #[must_use]
    pub fn dimensions(&self, data: &SyncedData) -> Dimensions {
        match data.body {
            BodyData::Marker(true) => return Dimensions::fixed(0.0, 0.0),
            BodyData::Interaction { width, height, .. } => {
                return Dimensions::fixed(width, height);
            }
            _ => {}
        }
        if let Some(buried) = buried_warden(self.kind, data.pose) {
            return buried;
        }
        let dimensions = if matches!(self.kind, EntityType::Player | EntityType::Mannequin) {
            data.pose.player_dimensions()
        } else {
            let size = if data.baby {
                EntitySize::baby_of(self.kind)
            } else {
                EntitySize::of(self.kind)
            };
            Dimensions::scalable(size.width, size.height).with_eye_height(size.eye_height)
        };
        dimensions.scaled(data.scale as f32)
    }

    #[must_use]
    pub fn eye_height(&self, data: &SyncedData) -> f64 {
        if let Some(height) = data.body.interaction_point_height() {
            return f64::from(INTERACTION_EYE_FACTOR * height);
        }
        f64::from(self.dimensions(data).eye_height)
    }

    #[must_use]
    pub fn box_height(&self, data: &SyncedData) -> f64 {
        f64::from(self.dimensions(data).height)
    }
}
