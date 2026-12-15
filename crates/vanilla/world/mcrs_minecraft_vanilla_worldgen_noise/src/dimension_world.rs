use std::sync::Arc;

use bevy_app::SubApp;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_worldgen_seed_map::{SeedMap, StructureIndex};
use tracing::error;

use crate::plan_dimensions::{DimensionDecorations, DimensionPlans};

pub(crate) fn build_dimension_world(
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
    let Some(decorations) = host.get_resource::<DimensionDecorations>() else {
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
    let terrain = plan
        .terrain
        .context(build.type_config.min_y, build.type_config.section_count);
    let inputs = plan.terrain.index_inputs(
        &terrain,
        &decoration.structures,
        decoration.world_states(),
        decoration.climate(),
    );
    match StructureIndex::new(inputs) {
        Ok(index) => {
            sub_app.insert_resource(SeedMap::new(Arc::new(index)));
        }
        Err(error) => error!(%error, "the dimension has no structure index"),
    }
}
