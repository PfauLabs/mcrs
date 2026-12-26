use std::sync::Arc;

use bevy_app::SubApp;
use mcrs_minecraft_engine_world::{DimensionBuild, DimensionSeed, NotInSeed};
use mcrs_minecraft_worldgen_seed_map::SeedMap;

use crate::plan_dimensions::DimensionPlans;
use mcrs_minecraft_core::Baked;

pub(crate) fn build_dimension_world(
    seed: &DimensionSeed,
    build: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) -> Result<(), NotInSeed> {
    let Some(index) = seed
        .get::<Baked<DimensionPlans>>()?
        .and_then(|plans| plans.0.get(build.dimension.location()))
        .map(|worldgen| &worldgen.structures)
    else {
        return Ok(());
    };
    sub_app.insert_resource(SeedMap::new(Arc::clone(index)));
    Ok(())
}
