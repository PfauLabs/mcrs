use bevy_app::App;
use bevy_app::Plugin;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_kind::is_mob;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiScratch;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_resource::TagKey;

pub struct StillAi;

impl MobAi for StillAi {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = Some(PANIC_CAUSES);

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
}

pub struct StillAiPlugin;

impl Plugin for StillAiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MobAiPlugin::<StillAi>::default())
            .add_observer(give_still_ai);
    }
}

fn give_still_ai(add: On<Add<Mob>>, mobs: Query<&EntityType>, mut commands: Commands) {
    let mob = add.event().entity;
    if mobs.get(mob).is_ok_and(|&kind| is_mob(kind)) {
        commands.entity(mob).set_default_mind(StillAi);
    }
}

pub fn default_for_kind<A: MobAi + Send + Sync + 'static>(
    app: &mut App,
    kind: EntityType,
    mind: fn() -> A,
) {
    app.add_plugins(MobAiPlugin::<A>::default()).add_observer(
        move |add: On<Add<Mob>>, mobs: Query<&EntityType>, mut commands: Commands| {
            let mob = add.event().entity;
            if mobs.get(mob).is_ok_and(|&held| held == kind) {
                commands.entity(mob).set_default_mind(mind());
            }
        },
    );
}
