use mcrs_minecraft_entity_kind::{ClientMotion, UpdateInterval, is_living};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::Dimensions;
use uuid::Uuid;

use crate::motion::InterpolationForm;
use crate::seat::{BodyTicks, EntityBox, is_boat_or_minecart};
use crate::synced_data::{BodyData, SyncedData};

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
    pub fn interpolation_form(&self, data: &SyncedData) -> InterpolationForm {
        if let BodyData::TeleportDuration(ticks) = data.body {
            return InterpolationForm::Linear(ticks.max(0).cast_unsigned());
        }
        match self.kind {
            EntityType::Player => InterpolationForm::Path(FIXED_INTERPOLATION_TICKS),
            EntityType::Shulker => InterpolationForm::None,
            EntityType::FishingBobber | EntityType::ExperienceOrb => {
                InterpolationForm::Linear(FIXED_INTERPOLATION_TICKS)
            }
            kind if is_boat_or_minecart(kind) => {
                InterpolationForm::Linear(FIXED_INTERPOLATION_TICKS)
            }
            kind if is_living(kind) => match UpdateInterval::of(kind) {
                UpdateInterval::Ticks(ticks) => InterpolationForm::Path(ticks.get()),
                UpdateInterval::Never => InterpolationForm::None,
            },
            _ => InterpolationForm::None,
        }
    }

    #[must_use]
    pub fn is_simulated(&self) -> bool {
        matches!(ClientMotion::of(self.kind), ClientMotion::Simulated(_))
    }

    #[must_use]
    pub fn dimensions(&self, data: &SyncedData, ticks: BodyTicks) -> Dimensions {
        EntityBox::of(self.kind, data, ticks).dimensions()
    }

    #[must_use]
    pub fn eye_height(&self, data: &SyncedData, ticks: BodyTicks) -> f64 {
        f64::from(self.dimensions(data, ticks).eye_height)
    }

    #[must_use]
    pub fn box_height(&self, data: &SyncedData, ticks: BodyTicks) -> f64 {
        f64::from(self.dimensions(data, ticks).height)
    }
}
