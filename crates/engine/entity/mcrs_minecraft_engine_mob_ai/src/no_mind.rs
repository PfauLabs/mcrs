use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::AiScratch;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_resource::TagKey;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct NoMind;

impl MobAi for NoMind {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = None;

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
        _: &mut AiScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
    }

    fn tick<W, P>(&mut self, _: &Turn<'_, W, P>, _: &mut MobGoals, _: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
    }
}
