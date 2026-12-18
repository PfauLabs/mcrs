#![no_std]

extern crate alloc;

mod damage_source;
mod damage_tags;
mod damage_type_rules;
mod defence;
mod drowning;
mod hit;
mod hit_record;
mod hit_report;
mod hurt;
mod knockback;
mod vitals;

pub use damage_source::DamageSource;
pub use damage_tags::DamageTags;
pub use damage_type_rules::DamageTypeRules;
pub use defence::Defence;
pub use drowning::{
    AIR_REFILL_PER_TICK, AirSupply, DEFAULT_MAX_AIR, DROWNING_DAMAGE, DROWNING_THRESHOLD,
    tick_air_supply,
};
pub use hit::Hit;
pub use hit_record::HitRecord;
pub use hit_record::LastHit;
pub use hit_report::{HitOutcome, HitReport};
pub use hurt::{hurt, preview};
pub use knockback::{Footing, knockback};
pub use vitals::Vitals;
