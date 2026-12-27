use mcrs_minecraft_entity_key::EntityUuid;

use crate::DamageSource;
use crate::DamageTags;

const MEMORY_TICKS: u64 = 100;

#[cfg_attr(
    feature = "bevy",
    derive(bevy_ecs::component::Component),
    component(storage = "SparseSet")
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HurtBy {
    pub attacker: EntityUuid,
    pub tick: u64,
}

impl HurtBy {
    #[must_use]
    pub fn of(source: &DamageSource, tags: DamageTags, tick: u64) -> Option<Self> {
        let attacker = source.cause.causing?;
        (!tags.contains(DamageTags::NO_ANGER)).then_some(Self { attacker, tick })
    }

    #[must_use]
    pub fn has_expired(self, attacker_alive: bool, at: u64) -> bool {
        !attacker_alive || at.saturating_sub(self.tick) > MEMORY_TICKS
    }
}
