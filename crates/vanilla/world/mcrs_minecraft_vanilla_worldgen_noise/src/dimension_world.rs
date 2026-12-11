use std::sync::Arc;

use bevy_app::SubApp;
use bevy_ecs::world::World;
use mcrs_engine_cell::CellIndex;
use mcrs_minecraft_engine_column_lifecycle::OwnedColumns;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_worldgen_feature::placer::WorldStates;
use mcrs_minecraft_worldgen_seed_map::{SeedMap, StructureIndex};
use mcrs_minecraft_worldgen_staging::Decoration;
use tracing::error;

use crate::plan_dimensions::DimensionPlans;

pub(crate) fn build_dimension_world<D: Decoration>(
    host: &World,
    build: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) {
    let first_cell = sub_app
        .world()
        .get_resource::<OwnedColumns>()
        .is_none_or(|owned| owned.index() == CellIndex(0));
    if !first_cell {
        return;
    }
    let Some(plan) = host
        .get_resource::<DimensionPlans<D>>()
        .and_then(|plans| plans.0.get(build.dimension.location()))
    else {
        return;
    };
    let Some(tables) = plan.decoration.structure_tables() else {
        return;
    };
    let terrain = plan
        .terrain
        .context(build.type_config.min_y, build.type_config.section_count);
    let empty = WorldStates::default();
    let inputs = plan.terrain.index_inputs(
        &terrain,
        tables,
        plan.decoration.world_states().unwrap_or(&empty),
        plan.decoration.climate().unwrap_or(&[]),
    );
    match StructureIndex::new(inputs) {
        Ok(index) => {
            sub_app.insert_resource(SeedMap::new(Arc::new(index)));
        }
        Err(error) => error!(%error, "the dimension has no structure index"),
    }
}
