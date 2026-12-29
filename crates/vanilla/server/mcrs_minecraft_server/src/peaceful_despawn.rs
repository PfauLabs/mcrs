use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity_kind::is_allowed_in_peaceful;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

pub(crate) fn is_peaceful(difficulty: Res<WorldDifficulty>) -> bool {
    difficulty.difficulty() == Difficulty::Peaceful
}

pub(crate) fn despawn_not_allowed_in_peaceful(
    mut commands: Commands,
    mobs: Query<(Entity, &EntityType), With<Mob>>,
) {
    for (mob, &entity_type) in &mobs {
        if !is_allowed_in_peaceful(entity_type) {
            commands.entity(mob).try_despawn();
        }
    }
}
