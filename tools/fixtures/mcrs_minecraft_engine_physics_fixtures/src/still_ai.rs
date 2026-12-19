use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;

static STILL_RULES: AiRules = AiRules {
    idle_reset_range: 0.0,
};

pub(crate) struct StillAi;

impl MobAi for StillAi {
    fn rules(&self) -> &'static AiRules {
        &STILL_RULES
    }

    fn evaluate<W, P>(&mut self, _turn: &Turn<'_, W, P>, _intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
    }
}

pub(crate) fn still_ai(kind: &'static EntityTypeData) -> Option<StillAi> {
    kind.mob().map(|_| StillAi)
}
