use bevy_app::App;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::{KeyedGoal, MobGoals};
use mcrs_minecraft_mob_ai::{
    AiRules, AiScratch, GoalWorld, MobAi, PlayerRows, TargetCandidates, Turn,
};
use mcrs_minecraft_mob_view::{DamageRecord, Intents};
use mcrs_minecraft_vanilla_mob_ai::FarmAnimal;
use mcrs_minecraft_vanilla_mob_ai::FarmAnimalGoals;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SeenTurn {
    pub(crate) idle_time: u32,
    pub(crate) damage: Option<DamageRecord>,
}

#[derive(Clone)]
pub(crate) struct PigWatch {
    pub(crate) goals: FarmAnimalGoals,
    pub(crate) turns: Vec<SeenTurn>,
}

impl MobAi for PigWatch {
    fn rules(&self) -> &'static AiRules {
        self.goals.rules()
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        self.goals.goals()
    }

    fn evaluate<W, P>(
        &mut self,
        turn: &Turn<'_, W, P>,
        goals: &mut MobGoals,
        intents: &mut Intents,
        scratch: &mut AiScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        self.goals.evaluate(turn, goals, intents, scratch);
        self.turns.push(SeenTurn {
            idle_time: turn.view.idle_time,
            damage: turn.view.damage,
        });
    }
}

fn pig_watch(entity_type: EntityType) -> Option<PigWatch> {
    (entity_type == EntityType::Pig).then(|| PigWatch {
        goals: FarmAnimalGoals::new(FarmAnimal::Pig),
        turns: Vec::new(),
    })
}

pub(crate) fn add_pig_watch(app: &mut App) {
    app.add_dimension_plugin(MobAiPlugin::new(pig_watch).with_panic_causes(PANIC_CAUSES));
}
