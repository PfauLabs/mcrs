#![no_std]

mod age_scale;
mod baby_base_scale;
mod by_type;
mod client_motion;
mod entity_class;
mod entity_size;
mod entity_type_table;
mod fire_immune;
mod has_kind;
mod head_limits;
#[cfg(feature = "bevy")]
pub mod kind;
mod tame;
mod tracking;
mod variant_indices;
mod walk_target_factor;

pub use age_scale::AgeScale;
pub use baby_base_scale::BabyBaseScale;
pub use client_motion::{ClientMotion, PreciseSync};
pub use entity_class::{is_living, is_mob};
pub use entity_size::EntitySize;
pub use fire_immune::FireImmune;
pub use has_kind::has_kind;
pub use head_limits::HeadLimits;
pub use tame::Tame;
pub use tracking::{TrackingRange, TracksVelocity, UpdateInterval};
pub use variant_indices::VariantIndices;
pub use walk_target_factor::WalkTargetFactor;
