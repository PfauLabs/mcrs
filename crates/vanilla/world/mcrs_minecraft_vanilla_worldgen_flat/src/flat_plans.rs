use std::collections::BTreeMap;

use bevy_app::AppExit;
use bevy_ecs::prelude::{Commands, Res, Resource};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_dimension::DimensionList;
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_worldgen_flat::FlatSettings;
use tracing::error;

#[derive(Resource, Default)]
pub(crate) struct FlatPlans(pub(crate) BTreeMap<ResourceLocationBuf, FlatSettings>);

pub(crate) fn build_flat_plans(
    mut commands: Commands,
    (generators, list): (Res<DimensionGenerators>, Res<DimensionList>),
    blocks: Res<Blocks>,
    registries: Res<CurrentRegistries>,
) {
    let mut plans = FlatPlans::default();
    let mut failed = false;
    for key in list.keys().iter() {
        let Some(ChunkGenerator::Flat(generator)) = generators
            .get(&list, key)
            .map(|generation| &generation.generator)
        else {
            continue;
        };
        let dimension = key.location();
        match FlatSettings::read(generator, &blocks, &registries) {
            Ok(settings) => {
                plans.0.insert(dimension.clone(), settings);
            }
            Err(error) => {
                error!(%dimension, "{error}");
                failed = true;
            }
        }
    }
    if failed {
        commands.write_message(AppExit::error());
    }
    commands.insert_resource(plans);
}
