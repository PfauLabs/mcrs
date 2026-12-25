use bevy_app::App;
use bevy_app::Plugin;
use bevy_app::PreUpdate;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::ScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Res;
use bevy_ecs::system::ScheduleSystem;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_table::collision_table;
use mcrs_minecraft_core::Versioned;
use mcrs_minecraft_engine_registries::RegistryVersion;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PhysicsTablesBuild;

fn build_tables(
    mut commands: Commands,
    blocks: Res<Blocks>,
    registries: Res<CurrentRegistries>,
    version: RegistryVersion,
    current: Option<Res<Versioned<Tables>>>,
) {
    if version.is_current(current.as_deref()) {
        return;
    }
    let Some(tags) = registries.tags::<Block>() else {
        tracing::error!("the registries declare no block tags; entities keep their tables");
        return;
    };
    commands.insert_resource(version.stamp(Tables::new(collision_table(&blocks, &tags))));
}

pub(crate) fn bake_physics_tables() -> ScheduleConfigs<ScheduleSystem> {
    build_tables.run_if(
        resource_exists::<Blocks>.and_then(resource_exists_and_changed::<CurrentRegistries>),
    )
}

pub struct SharedPhysicsTablesPlugin;

impl Plugin for SharedPhysicsTablesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, bake_physics_tables());
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .share::<Versioned<Tables>>();
    }
}
