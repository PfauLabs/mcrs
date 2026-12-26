#![no_std]

extern crate alloc;

mod air;
mod damage_source;
mod damage_tags;
mod damage_type_rules;
mod defence;
mod dying_state;
mod fire_ticks;
mod health_state;
mod hit;
mod hit_gate;
mod hit_record;
mod hit_report;
mod hurt;
mod hurt_timers_state;
mod knockback;

pub use air::{Air, AirStep, Breath, Lungs};
pub use damage_source::DamageSource;
pub use damage_tags::DamageTags;
pub use damage_type_rules::DamageTypeRules;
pub use defence::Defence;
pub use dying_state::DyingState;
pub use fire_ticks::{BurnStep, Extinguish, FireContact, FireTicks, Flammability};
pub use health_state::{HealthState, max_health};
pub use hit::Hit;
pub use hit_gate::HitGate;
pub use hit_record::HitRecordState;
pub use hit_record::LastHit;
pub use hit_report::{HitOutcome, HitReport, HitResult};
pub use hurt::{hurt, preview};
pub use hurt_timers_state::{HURT_COOLDOWN, HurtTimersState};
pub use knockback::{Footing, Knockback, knockback};
