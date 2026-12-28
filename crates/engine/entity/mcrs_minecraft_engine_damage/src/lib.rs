mod apply_hits;
mod bake_damage_types;
mod crowd_count;
mod damage_plugin;
mod damage_request;
mod damage_set;
mod damaged;
mod forget_attackers;
mod pending_hits;

pub use apply_hits::{Defences, TargetDefences};
pub use bake_damage_types::{ImmunityTable, damage_type_id};
pub use crowd_count::{Crowd, CrowdCounts, CrowdMember, Seat};
pub use damage_plugin::DamagePlugin;
pub use damage_request::{DamageRequest, HitKey, HitTarget};
pub use damage_set::DamageSet;
pub use damaged::Damaged;
pub use pending_hits::{CommandHits, PendingHits};
