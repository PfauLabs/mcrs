#![no_std]

extern crate alloc;

mod apply_effect_edit;
mod clear_effects;
mod effect_changed;
mod effect_edit;
mod mob_effect_plugin;
mod send_effect_packets;
mod tick_effects;

pub use effect_edit::{EffectAction, EffectEdit};
pub use mob_effect_plugin::{MobEffectPlugin, MobEffectSet};
