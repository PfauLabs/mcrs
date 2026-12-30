#![no_std]

extern crate alloc;

mod baby;
mod custom_name;
mod entity_flags;
mod entity_scale;
mod frozen_ticks;
mod invisible;
mod name_visible;
mod player_sprinting;
mod shift_key;
mod shown_health;
mod sleeping_position;
mod tags;
mod variant_id;

pub use baby::Baby;
pub use custom_name::CustomName;
pub use entity_flags::{FallFlying, OnFire, Sitting, SpinAttacking, Swimming, UsingItem};
pub use entity_scale::EntityScale;
pub use frozen_ticks::FrozenTicks;
pub use invisible::Invisible;
pub use name_visible::NameVisible;
pub use player_sprinting::PlayerSprinting;
pub use shift_key::ShiftKey;
pub use shown_health::ShownHealth;
pub use sleeping_position::SleepingPosition;
pub use tags::Tags;
pub use variant_id::VariantId;
