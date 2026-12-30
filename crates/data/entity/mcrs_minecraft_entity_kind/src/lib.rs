#![no_std]

mod age_scale;
mod baby_base_scale;
mod blocks_placement;
mod by_type;
mod client_motion;
mod corpse_removal;
mod entity_class;
mod entity_size;
mod entity_type_table;
mod fire_immune;
mod fluid_test;
mod has_kind;
mod head_limits;
#[cfg(feature = "bevy")]
pub mod kind;
mod tracking;
mod variant_indices;
mod walk_target_factor;

pub use age_scale::AgeScale;
pub use baby_base_scale::BabyBaseScale;
pub use blocks_placement::BlocksPlacement;
pub use client_motion::{ClientMotion, PreciseSync};
pub use corpse_removal::CORPSE_REMOVAL_TICKS;
pub use entity_class::{is_allowed_in_peaceful, is_living, is_mob, is_summonable, is_tame};
pub use entity_size::EntitySize;
pub use fire_immune::FireImmune;
pub use fluid_test::FluidTest;
pub use has_kind::has_kind;
pub use head_limits::HeadLimits;
pub use tracking::{TrackingRange, TracksVelocity, UpdateInterval};
pub use variant_indices::VariantIndices;
pub use walk_target_factor::WalkTargetFactor;
