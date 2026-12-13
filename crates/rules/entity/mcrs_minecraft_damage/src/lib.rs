#![no_std]

extern crate alloc;

mod damage_source;
mod damage_tags;
mod damage_type_rules;
mod defence;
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
pub use hit::Hit;
pub use hit_record::HitRecord;
pub use hit_record::LastHit;
pub use hit_report::{HitOutcome, HitReport};
pub use hurt::{HurtRules, hurt, preview};
pub use knockback::{Footing, knockback};
pub use vitals::Vitals;
