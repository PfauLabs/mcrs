use std::sync::Arc;

use bevy_app::SubApp;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_worldgen_seed_map::SeedMap;

use crate::plan_dimensions::DimensionPlans;

pub(crate) fn build_dimension_world(
    host: &World,
    build: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) {
    let Some(index) = host
        .get_resource::<DimensionPlans>()
        .and_then(|plans| plans.0.get(build.dimension.location()))
        .and_then(|worldgen| worldgen.structures.as_ref())
    else {
        return;
    };
    sub_app.insert_resource(SeedMap::new(Arc::clone(index)));
}
