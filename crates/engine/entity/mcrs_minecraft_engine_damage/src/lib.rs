mod apply_hits;
mod bake_damage_types;
mod count_timers;
mod crowd_count;
mod damage_plugin;
mod damage_request;
mod damage_set;
mod damaged;
mod died;
mod health;
mod health_request;
mod pending_hits;
mod respawn_request;
mod spawn_health;

pub use apply_hits::Defences;
pub use bake_damage_types::ImmunityTable;
pub use crowd_count::{Crowd, CrowdCounts, CrowdMember, Seat};
pub use damage_plugin::{DamagePlugin, HealthRequestPlugin};
pub use damage_request::{DamageRequest, HitTarget};
pub use damage_set::DamageSet;
pub use damaged::Damaged;
pub use died::Died;
pub use health::{Dying, DyingCause, Health, HitRecord, HurtTimers};
pub use health_request::{HealthRequest, HealthWrite};
pub use pending_hits::{CommandHits, PendingHits, time_before_tick, time_in_tick};
pub use respawn_request::RespawnRequest;
pub use spawn_health::{
    InitialHealth, player_max_health, spawn_health, spawn_health_now, type_max_health,
};
