use std::sync::Arc;

use bevy_app::SubApp;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_worldgen_feature::placer::WorldStates;
use mcrs_minecraft_worldgen_seed_map::{SeedMap, StructureIndex};
use mcrs_minecraft_worldgen_staging::Decoration;
use tracing::error;

use crate::plan_dimensions::{DimensionDecorations, DimensionPlans};

pub(crate) fn build_dimension_world<D: Decoration>(
    host: &World,
    build: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) {
    let dimension = build.dimension.location();
    let Some(plan) = host
        .get_resource::<DimensionPlans>()
        .and_then(|plans| plans.0.get(dimension))
    else {
        return;
    };
    let Some(decorations) = host.get_resource::<DimensionDecorations<D>>() else {
        error!(%dimension, "the dimension has a plan but no decorations; it has no structure index");
        return;
    };
    let planned_again;
    let decoration = if let Some(decoration) = decorations.get(dimension) {
        decoration
    } else {
        let Some(decoration) = decorations.plan_again(host, build) else {
            return;
        };
        planned_again = decoration;
        &planned_again
    };
    let Some(tables) = decoration.structure_tables() else {
        return;
    };
    let terrain = plan
        .terrain
        .context(build.type_config.min_y, build.type_config.section_count);
    let empty = WorldStates::default();
    let inputs = plan.terrain.index_inputs(
        &terrain,
        tables,
        decoration.world_states().unwrap_or(&empty),
        decoration.climate().unwrap_or(&[]),
    );
    match StructureIndex::new(inputs) {
        Ok(index) => {
            sub_app.insert_resource(SeedMap::new(Arc::new(index)));
        }
        Err(error) => error!(%error, "the dimension has no structure index"),
    }
}
