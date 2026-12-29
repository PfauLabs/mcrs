use crate::{AngerDuration, Candidate, CombatFacts, GoalWorld, PlayerRows, TargetCandidates};
use alloc::vec::Vec;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_goals::{KeyedGoal, KeyedRandom, MobGoals, Part};
use mcrs_minecraft_mob_view::{Intents, MobView};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_resource::TagKey;

#[derive(Debug, Default)]
pub struct AiScratch {
    pub(crate) targets: Vec<(f64, Candidate)>,
}

pub trait MobAi {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>>;

    fn rules(&self) -> &'static AiRules;

    fn goals(&self) -> &'static [KeyedGoal] {
        &[]
    }

    fn anger(&self) -> Option<AngerDuration> {
        None
    }

    fn evaluate<W, P>(
        &mut self,
        turn: &Turn<'_, W, P>,
        goals: &mut MobGoals,
        intents: &mut Intents,
        scratch: &mut AiScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized;

    fn tick<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized;
}

#[derive(Debug)]
pub struct Turn<'a, W: ?Sized, P: ?Sized> {
    pub tick: u64,
    pub tick_count: u64,
    pub seed: WorldSeed,
    pub view: &'a MobView,
    pub players: &'a P,
    pub world: &'a W,
    pub combat: CombatFacts,
}

impl<W: ?Sized, P: ?Sized> Turn<'_, W, P> {
    #[must_use]
    pub fn random(&self, part: Part) -> KeyedRandom {
        KeyedRandom::new(self.seed, &self.view.key, self.tick, part)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiRules {
    pub idle_reset_range: f64,
}
