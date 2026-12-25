use bevy_app::App;
use bevy_app::AppExit;
use bevy_app::Plugin;
use bevy_ecs::world::World;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_table::collision_table;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_registries::CurrentRegistries;

fn bake_physics_tables(world: &mut World) -> Result<(), &'static str> {
    let blocks = world.get_resource::<Blocks>().ok_or("Blocks")?;
    let registries = world
        .get_resource::<CurrentRegistries>()
        .ok_or("CurrentRegistries")?;
    let Some(tags) = registries.tags::<Block>() else {
        tracing::error!("the registries declare no block tags; entities do not move");
        return Ok(());
    };
    let tables = Tables::new(collision_table(blocks, &tags));
    world.insert_resource(Baked::new(tables));
    Ok(())
}

pub struct PhysicsTablesPlugin;

impl Plugin for PhysicsTablesPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .share::<Baked<Tables>>();
    }

    fn finish(&self, app: &mut App) {
        if let Err(missing) = bake_physics_tables(app.world_mut()) {
            tracing::error!(
                "the physics tables cannot be baked because {missing} is missing; add \
                 PhysicsTablesPlugin after the plugin that loads the registries"
            );
            app.world_mut().write_message(AppExit::error());
        }
    }
}
