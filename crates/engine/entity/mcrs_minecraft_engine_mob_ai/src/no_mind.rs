use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::TargetScratch;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct NoMind;

impl MobAi for NoMind {
    fn rules(&self) -> &'static AiRules {
        &AiRules {
            idle_reset_range: 0.0,
        }
    }

    fn evaluate<W, P>(
        &mut self,
        _: &Turn<'_, W, P>,
        _: &mut MobGoals,
        _: &mut Intents,
        _: &mut TargetScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
    }
}
