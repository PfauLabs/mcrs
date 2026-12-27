use crate::{Combat, GoalWorld, PlayerRows, TargetCandidates, TargetScratch};
use mcrs_minecraft_goals::{KeyedGoal, KeyedRandom, MobGoals, Part};
use mcrs_minecraft_mob_view::{Intents, MobView};
use mcrs_minecraft_random::WorldSeed;

pub trait MobAi {
    fn rules(&self) -> &'static AiRules;

    fn goals(&self) -> &'static [KeyedGoal] {
        &[]
    }

    fn evaluate_combat<W, P, C>(
        &mut self,
        turn: &Turn<'_, W, P>,
        combat: &Combat<'_, C>,
        scratch: &mut TargetScratch,
        goals: &mut MobGoals,
        intents: &mut Intents,
    ) where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
        C: TargetCandidates + ?Sized,
    {
        let _ = (combat, scratch);
        self.evaluate(turn, goals, intents);
    }

    fn evaluate<W, P>(
        &mut self,
        turn: &Turn<'_, W, P>,
        goals: &mut MobGoals,
        intents: &mut Intents,
    ) where
        W: GoalWorld + ?Sized,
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
