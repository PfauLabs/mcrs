use bevy_app::{FixedUpdate, SubApp};
use bevy_ecs::prelude::Res;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::World;
use mcrs_engine_cell::CellIndex;
use mcrs_minecraft_engine_column_lifecycle::OwnedColumns;
use mcrs_minecraft_engine_columns::{PendingColumnFacts, StoredColumnLandSet};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_worldgen_seed_map::SeedMap;
use std::sync::Arc;
use tracing::warn;

use crate::dimension_plans::DimensionPlans;
use crate::saved_monuments::rebuild_saved_monument_rooms;

pub(crate) fn build_dimension_world(
    host: &World,
    build: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) {
    let first_cell = sub_app
        .world()
        .get_resource::<OwnedColumns>()
        .is_none_or(|owned| owned.index() == CellIndex(0));
    if first_cell {
        insert_fill_context(host, build, sub_app);
    }
    sub_app.add_systems(
        FixedUpdate,
        rebuild_saved_monument_rooms
            .in_set(TickSet::DomainInput)
            .after(StoredColumnLandSet)
            .run_if(|landed: Option<Res<PendingColumnFacts>>| {
                landed.is_some_and(|landed| !landed.0.is_empty())
            }),
    );
}

fn insert_fill_context(host: &World, build: &DimensionBuild<'_>, sub_app: &mut SubApp) {
    let dimension = build.dimension.location();
    let Some(plan) = host
        .get_resource::<DimensionPlans>()
        .and_then(|plans| plans.0.get(dimension))
    else {
        return;
    };
    let fill = plan.fill_context(build.type_config.min_y, build.type_config.section_count);
    if fill.terrain.terrain.is_some() && fill.features.is_none() {
        warn!(%dimension, "no feature program for this dimension; it will place no features");
    }
    if let Some(index) = &fill.structures {
        sub_app.insert_resource(SeedMap::new(Arc::clone(index)));
    }
    sub_app.insert_resource(fill);
}
