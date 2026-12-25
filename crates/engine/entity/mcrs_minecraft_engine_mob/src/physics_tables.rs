use bevy_app::App;
use bevy_app::Plugin;
use bevy_app::PreUpdate;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Res;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_table::collision_table;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_registries::CurrentRegistries;

fn bake_physics_tables(
    mut commands: Commands,
    blocks: Res<Blocks>,
    registries: Res<CurrentRegistries>,
) {
    let Some(tags) = registries.tags::<Block>() else {
        tracing::error!("the registries declare no block tags; entities do not move");
        commands.remove_resource::<Baked<Tables>>();
        return;
    };
    commands.insert_resource(Baked::new(Tables::new(collision_table(&blocks, &tags))));
}

pub struct PhysicsTablesPlugin;

impl Plugin for PhysicsTablesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            bake_physics_tables.run_if(
                resource_exists::<Blocks>
                    .and_then(resource_exists_and_changed::<CurrentRegistries>),
            ),
        );
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .share::<Baked<Tables>>();
    }
}
