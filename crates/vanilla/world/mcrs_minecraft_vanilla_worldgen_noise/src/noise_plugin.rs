use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{SystemSet, any_with_component};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_cells::TickDimensions;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimensions::GeneratorType;
use mcrs_minecraft_engine_generation::{GenerationSet, GeneratorAppExt};
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_registries::CurrentRegistries;
use tracing::error;

use crate::generation_stage::RELEASABLE_COLUMNS;
use crate::plan_dimensions::{NOISE, NoiseTables, plan, read};
use crate::world_generation::{
    ReleasableColumns, WorldGeneration, attach, collect_world_columns, request_world_columns,
};

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorldGenerationSet {
    Collect,
    Request,
}

#[derive(Clone, Copy, Debug)]
pub struct NoiseWorldgenPlugin {
    pub releasable_columns: usize,
}

impl Default for NoiseWorldgenPlugin {
    fn default() -> Self {
        Self {
            releasable_columns: RELEASABLE_COLUMNS,
        }
    }
}

impl Plugin for NoiseWorldgenPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ReleasableColumns(self.releasable_columns));
        app.add_generator_type(GeneratorType {
            id: NOISE,
            read,
            plan,
            attach,
        });
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .share::<Baked<NoiseTables>>();
        app.add_systems(
            TickDimensions,
            (
                collect_world_columns
                    .in_set(WorldGenerationSet::Collect)
                    .before(GenerationSet::Deliver),
                request_world_columns
                    .in_set(WorldGenerationSet::Request)
                    .after(GenerationSet::Route),
            )
                .run_if(any_with_component::<WorldGeneration>),
        );
    }

    fn finish(&self, app: &mut App) {
        let world = app.world();
        let (Some(registries), Some(blocks), Some(predicates)) = (
            world.get_resource::<CurrentRegistries>(),
            world.get_resource::<Blocks>(),
            world.get_resource::<BlockHeightmapPredicates>(),
        ) else {
            error!("no registries or heightmap predicates; no noise dimension can generate");
            return;
        };
        let tables = NoiseTables::bake(registries, blocks, predicates);
        app.insert_resource(Baked::new(tables));
    }
}
