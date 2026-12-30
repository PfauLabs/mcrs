use std::sync::Arc;

use bevy_app::{App, Plugin, Startup, SubApp};
use bevy_ecs::prelude::{Commands, Res};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_columns::ColumnProduction;
use mcrs_minecraft_engine_world::{
    DimensionBuild, DimensionBuilders, DimensionSeed, NotInSeed, StageHosts,
};
use mcrs_minecraft_light_engine::block_light::{BlockLightRegistry, block_light_registry};
use mcrs_minecraft_light_engine::level::LightBounds;
use mcrs_minecraft_light_engine::world::LightWorld;

use crate::cold_light::ColdLightLink;
use crate::dim_light_plugin::DimLightPlugin;
use crate::light_link::LightLink;

#[derive(Clone, Copy, Debug, Default)]
pub struct LightingPlugin;

impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, insert_block_light_registry);
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.seed::<BlockLightRegistry>();
        builders.add(build_dimension_light);
    }

    fn finish(&self, app: &mut App) {
        StageHosts::open_lights(app.world_mut());
    }
}

fn insert_block_light_registry(mut commands: Commands, blocks: Res<Blocks>) {
    commands.insert_resource(BlockLightRegistry(block_light_registry(&blocks)));
}

fn build_dimension_light(
    seed: &DimensionSeed,
    build: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) -> Result<(), NotInSeed> {
    let Some(registry) = seed.get::<BlockLightRegistry>()? else {
        return Ok(());
    };
    let bounds =
        LightBounds::from_dimension(build.type_config.min_y, build.type_config.section_count);
    let light_world = || {
        let world = LightWorld::new(Arc::clone(&registry.0), bounds);
        if build.has_sky_light {
            world
        } else {
            world.without_sky()
        }
    };
    let light_host = seed.stage_hosts().lights;
    sub_app.insert_resource(LightLink::open(light_world(), light_host));
    if sub_app.world().contains_resource::<ColumnProduction>() {
        sub_app.insert_resource(ColdLightLink::open(light_world(), light_host));
    }
    sub_app.add_plugins(DimLightPlugin);
    Ok(())
}
