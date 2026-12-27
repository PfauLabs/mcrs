use mcrs_minecraft_entity_kind::HeadLimits;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::TargetScratch;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;

static STILL_RULES: AiRules = AiRules {
    idle_reset_range: 0.0,
};

pub struct StillAi;

impl MobAi for StillAi {
    fn rules(&self) -> &'static AiRules {
        &STILL_RULES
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

#[must_use]
pub fn still_ai(entity_type: EntityType) -> Option<StillAi> {
    HeadLimits::of(entity_type).map(|_| StillAi)
}
