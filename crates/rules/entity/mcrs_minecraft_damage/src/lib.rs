#![no_std]

extern crate alloc;

mod damage_source;
mod damage_tags;
mod damage_type_rules;
mod defence;
mod dying_state;
mod health_state;
mod hit;
mod hit_gate;
mod hit_record;
mod hit_report;
mod hurt;
mod hurt_state;
mod hurt_timers_state;
mod knockback;
mod max_health;

pub use damage_source::DamageSource;
pub use damage_tags::DamageTags;
pub use damage_type_rules::DamageTypeRules;
pub use defence::Defence;
pub use dying_state::{CORPSE_REMOVAL_TICKS, DyingState};
pub use health_state::HealthState;
pub use hit::Hit;
pub use hit_gate::HitGate;
pub use hit_record::HitRecordState;
pub use hit_record::LastHit;
pub use hit_report::{HitOutcome, HitReport};
pub use hurt::{hurt, preview};
pub use hurt_state::HurtState;
pub use hurt_timers_state::HurtTimersState;
pub use knockback::{Footing, Knockback, knockback};
pub use max_health::max_health;
