use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_entity_kind::{ClientMotion, UpdateInterval, is_living};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item::PaintingVariantValue;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_registries::Registry;
use uuid::Uuid;

use crate::motion::InterpolationForm;
use crate::seat::{BodyTicks, EntityBox, is_boat_or_minecart};
use crate::synced_data::{BodyData, PaintingPicture, SyncedData};

const FIXED_INTERPOLATION_TICKS: u32 = 3;
const PROJECTILE_PICK_RADIUS: f64 = 1.0;
const HANGING_DEPTH: f64 = 0.0625;
const HANGING_WALL_OFFSET: f64 = 0.46875;
const FRAME_SPAN: f64 = 0.75;
const MAP_FRAME_SPAN: f64 = 1.0;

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
    pub fn pick_radius(
        &self,
        data: &SyncedData,
        is_redirectable: impl Fn(EntityType) -> bool,
    ) -> Option<f64> {
        if data.is_dying() || data.body == BodyData::Marker(true) {
            return None;
        }
        match self.kind {
            EntityType::ItemFrame
            | EntityType::GlowItemFrame
            | EntityType::Painting
            | EntityType::LeashKnot
            | EntityType::Cushion
            | EntityType::EndCrystal
            | EntityType::Interaction
            | EntityType::FallingBlock
            | EntityType::Tnt => Some(0.0),
            EntityType::ShulkerBullet => Some(PROJECTILE_PICK_RADIUS),
            kind if is_living(kind) || is_boat_or_minecart(kind) => Some(0.0),
            kind => (data.body != BodyData::InGround(true) && is_redirectable(kind))
                .then_some(PROJECTILE_PICK_RADIUS),
        }
    }

    #[must_use]
    pub fn bounds(
        &self,
        data: &SyncedData,
        ticks: BodyTicks,
        position: DVec3,
        paintings: Option<&Registry<PaintingVariantValue>>,
    ) -> Option<Aabb> {
        match data.body {
            BodyData::ItemFrame { front, holds_map } => {
                let span = if holds_map {
                    MAP_FRAME_SPAN
                } else {
                    FRAME_SPAN
                };
                let along = front.normal().as_dvec3().abs();
                let size = DVec3::splat(span) - along * (span - HANGING_DEPTH);
                Some(hanging_box(position, front, DVec3::ZERO, size))
            }
            BodyData::Painting { front, variant } => {
                let size = |value: &PaintingVariantValue| (value.width.0, value.height.0);
                let (width, height) = match variant {
                    Some(PaintingPicture::Inline { width, height }) => (width, height),
                    Some(PaintingPicture::Entry(id)) => size(paintings?.get(id)?),
                    None => size(paintings?.values().first()?),
                };
                let normal = front.normal().as_dvec3();
                let left = DVec3::new(normal.z, 0.0, -normal.x);
                let even_shift = |length: i32| if length % 2 == 0 { 0.5 } else { 0.0 };
                let shift = left * even_shift(width) + DVec3::Y * even_shift(height);
                let size = left.abs() * f64::from(width)
                    + normal.abs() * HANGING_DEPTH
                    + DVec3::Y * f64::from(height);
                Some(hanging_box(position, front, shift, size))
            }
            _ => {
                let size = self.dimensions(data, ticks);
                Some(Aabb::of_body(position, size.width, size.height))
            }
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

fn hanging_box(position: DVec3, front: Direction, shift: DVec3, size: DVec3) -> Aabb {
    let cell_centre = position.floor() + DVec3::splat(0.5);
    let centre = cell_centre - front.normal().as_dvec3() * HANGING_WALL_OFFSET + shift;
    Aabb::new(centre - size * 0.5, centre + size * 0.5)
}
