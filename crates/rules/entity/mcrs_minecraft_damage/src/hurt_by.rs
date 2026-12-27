use mcrs_minecraft_entity_key::EntityUuid;

use crate::DamageSource;
use crate::DamageTags;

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
}
