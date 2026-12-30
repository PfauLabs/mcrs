#![no_std]

mod baby_scale;
mod client_motion;
mod entity_size;
mod entity_size_table;
mod fire_immune;
mod fluid_test;
mod has_kind;
#[cfg(feature = "bevy")]
pub mod kind;
mod life;
mod tracking;
mod variant_indices;
mod walk_target_factor;

pub use baby_scale::BabyScale;
pub use client_motion::{ClientMotion, PreciseSync};
pub use entity_size::EntitySize;
pub use fire_immune::FireImmune;
pub use fluid_test::FluidTest;
pub use has_kind::has_kind;
pub use life::{BlocksPlacement, CORPSE_REMOVAL_TICKS, HeadLimits, LivingKind, Tame};
pub use tracking::{TrackingRange, TracksVelocity, UpdateInterval};
pub use variant_indices::VariantIndices;
pub use walk_target_factor::WalkTargetFactor;
