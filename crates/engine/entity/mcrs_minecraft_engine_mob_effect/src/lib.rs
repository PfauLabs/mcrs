#![no_std]

extern crate alloc;

mod clear_effects;
mod effect_changed;
mod effect_edit;
mod mob_effect_plugin;
mod send_effect_packets;
mod tick_effects;

pub use effect_edit::{EffectAction, EffectEdit, EffectEditReview};
pub use mob_effect_plugin::{MobEffectPlugin, MobEffectSet};
