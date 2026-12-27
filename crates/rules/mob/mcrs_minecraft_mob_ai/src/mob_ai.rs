use crate::{AngerDuration, Candidate, CombatFacts, GoalWorld, PlayerRows, TargetCandidates};
use alloc::vec::Vec;
use mcrs_minecraft_goals::{KeyedGoal, KeyedRandom, MobGoals, Part};
use mcrs_minecraft_mob_view::{Intents, MobView};
use mcrs_minecraft_random::WorldSeed;

#[derive(Debug, Default)]
pub struct AiScratch {
    pub(crate) targets: Vec<(f64, Candidate)>,
}

pub trait MobAi {
    fn rules(&self) -> &'static AiRules;

    fn goals(&self) -> &'static [KeyedGoal] {
        &[]
    }

    fn temperament(&self) -> Temperament {
        Temperament::Passive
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Temperament {
    Passive,
    Neutral(AngerDuration),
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
