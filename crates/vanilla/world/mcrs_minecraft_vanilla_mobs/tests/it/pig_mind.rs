use bevy_app::App;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_vanilla_mobs::FarmAnimalGoals;

pub fn pig_mind() -> FarmAnimalGoals {
    FarmAnimalGoals::new(1.25)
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
