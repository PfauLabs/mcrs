use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Commands, Query, Res};
use mcrs_minecraft_core::{Difficulty, WorldDifficulty};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_tick::{TickSet, tick_runs_normally};
use mcrs_minecraft_entity_kind::is_allowed_in_peaceful;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

pub struct PeacefulDespawnPlugin;

impl Plugin for PeacefulDespawnPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DimPeacefulDespawnPlugin);
    }
}

#[derive(Clone)]
struct DimPeacefulDespawnPlugin;

impl Plugin for DimPeacefulDespawnPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            despawn_not_allowed_in_peaceful
                .run_if(tick_runs_normally)
                .run_if(is_peaceful)
                .in_set(TickSet::ClientInput),
        );
    }
}

fn is_peaceful(difficulty: Res<WorldDifficulty>) -> bool {
    difficulty.difficulty() == Difficulty::Peaceful
}

fn despawn_not_allowed_in_peaceful(
    mut commands: Commands,
    mobs: Query<(Entity, &EntityType), With<Mob>>,
) {
    for (mob, &entity_type) in &mobs {
        if !is_allowed_in_peaceful(entity_type) {
            commands.entity(mob).try_despawn();
        }
    }
}
