use std::borrow::Cow;

use mcrs_minecraft_entity_kind::HeadLimits;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;

static STILL_RULES: AiRules = AiRules {
    idle_reset_range: 0.0,
    path_costs: Cow::Borrowed(&[]),
};

pub struct StillAi;

impl MobAi for StillAi {
    fn rules(&self) -> &AiRules {
        &STILL_RULES
    }

    fn evaluate<W, P>(&mut self, _turn: &Turn<'_, W, P>, _intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
    }
}

pub(crate) fn still_ai(entity_type: EntityType) -> Option<StillAi> {
    HeadLimits::of(entity_type).map(|_| StillAi)
}
