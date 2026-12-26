use crate::effect_duration::EffectDuration;
use alloc::vec::Vec;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_numeric::{Inserted, OnEqual, SortKey, SortValue, SortedVec};

use crate::effect::{Effect, EffectLevel, Fate};
use crate::effect_change::{EffectChange, EffectOutcome};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct ActiveEffects {
    effects: SortedVec<Effect, ByKind>,
}

struct ByKind;

impl SortKey<'_, Effect> for ByKind {
    type Key = MobEffect;

    fn key(effect: &Effect) -> MobEffect {
        effect.kind
    }
}

impl SortValue<Effect> for ByKind {
    type Value = EffectLevel;

    fn value_mut(effect: &mut Effect) -> &mut EffectLevel {
        &mut effect.level
    }
}

impl ActiveEffects {
    #[must_use]
    pub fn get(&self, kind: MobEffect) -> Option<&Effect> {
        self.effects.get(self.position(kind).ok()?)
    }

    #[must_use]
    pub fn contains(&self, kind: MobEffect) -> bool {
        self.position(kind).is_ok()
    }

    #[must_use]
    pub fn breathes_water(&self) -> bool {
        self.contains(MobEffect::WaterBreathing) || self.contains(MobEffect::ConduitPower)
    }

    #[must_use]
    pub fn holds_breath(&self) -> bool {
        self.contains(MobEffect::BreathOfTheNautilus)
    }

    #[must_use]
    pub fn resists_fire(&self) -> bool {
        self.contains(MobEffect::FireResistance)
    }

    fn position(&self, kind: MobEffect) -> Result<usize, usize> {
        self.effects
            .binary_search_by_key(&kind, |effect| effect.kind)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Effect> {
        self.effects.iter()
    }

    pub fn amplifiers(&self) -> impl Iterator<Item = (MobEffect, u8)> {
        self.effects
            .iter()
            .filter(|effect| effect.level.duration != EffectDuration::Ticks(0))
            .map(|effect| (effect.kind, effect.level.amplifier))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.effects.is_empty()
    }

    pub fn add(
        &mut self,
        effect: Effect,
        admits: impl Fn(MobEffect) -> bool,
        changes: &mut Vec<EffectChange>,
    ) -> EffectOutcome {
        if !admits(effect.kind) {
            return EffectOutcome::Unchanged;
        }
        let added = EffectChange::Added(effect.snapshot());
        let kind = effect.kind;
        match self.effects.insert(effect, OnEqual::Keep) {
            Inserted::Kept { item, at } => {
                let Some(existing) = self.effects.value_mut(at) else {
                    return EffectOutcome::Unchanged;
                };
                let outcome = existing.merge(&item.level);
                if outcome == EffectOutcome::Changed {
                    changes.push(EffectChange::Updated(existing.snapshot(kind)));
                }
                outcome
            }
            Inserted::Added | Inserted::Replaced(_) => {
                changes.push(added);
                EffectOutcome::Changed
            }
        }
    }

    pub fn tick(&mut self, changes: &mut Vec<EffectChange>) {
        self.effects
            .extract_if(|effect| effect.level.tick(effect.kind, changes) == Fate::Ends)
            .for_each(drop);
    }

    pub fn remove(&mut self, kind: MobEffect, changes: &mut Vec<EffectChange>) -> EffectOutcome {
        if self.effects.remove(&kind).is_none() {
            return EffectOutcome::Unchanged;
        }
        changes.push(EffectChange::Removed(kind));
        EffectOutcome::Changed
    }

    pub fn clear(&mut self, changes: &mut Vec<EffectChange>) -> EffectOutcome {
        if self.effects.is_empty() {
            return EffectOutcome::Unchanged;
        }
        changes.extend(
            self.effects
                .extract_if(|_| true)
                .map(|effect| EffectChange::Removed(effect.kind)),
        );
        EffectOutcome::Changed
    }

    pub fn count_down(&mut self) {
        for level in self.effects.values_mut() {
            level.duration.count_down();
        }
    }

    pub fn replace(&mut self, effect: Effect) {
        self.effects.insert(effect, OnEqual::Replace);
    }
}
