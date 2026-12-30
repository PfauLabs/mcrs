use bevy_app::App;
use bevy_app::Plugin;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::{KeyedGoal, MobGoals};
use mcrs_minecraft_mob_ai::{
    AiRules, AiScratch, GoalWorld, MobAi, PlayerRows, TargetCandidates, Turn,
};
use mcrs_minecraft_mob_view::{DamageRecord, Intents};
use mcrs_minecraft_resource::TagKey;
use mcrs_minecraft_vanilla_mobs::FarmAnimalGoals;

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
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = Some(PANIC_CAUSES);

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

    fn tick<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        self.goals.tick(turn, goals, intents);
    }
}

#[derive(Clone)]
struct PigWatchPlugin;

impl Plugin for PigWatchPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MobAiPlugin::<PigWatch>::default())
            .add_observer(watch_pig);
    }
}

fn watch_pig(add: On<Add<Mob>>, mobs: Query<&EntityType>, mut commands: Commands) {
    let mob = add.event().entity;
    if mobs.get(mob).is_ok_and(|&kind| kind == EntityType::Pig) {
        commands.entity(mob).set_mind(PigWatch {
            goals: FarmAnimalGoals::new(1.25),
            turns: Vec::new(),
        });
    }
}

pub(crate) fn add_pig_watch(app: &mut App) {
    app.add_dimension_plugin(PigWatchPlugin);
}
