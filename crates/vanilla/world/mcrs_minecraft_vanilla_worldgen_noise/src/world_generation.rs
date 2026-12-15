use std::num::NonZeroUsize;

use bevy_app::AppExit;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::world::World;
use mcrs_engine_link::{Link, Placement};
use mcrs_minecraft_engine_generation::{ColumnAnswers, ColumnRequests, claim_generation};
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_worldgen_seed_map::SeedMap;
use mcrs_minecraft_worldgen_staging::Decoration;
use mcrs_voxel::SectionPos;
use tracing::error;

use crate::generation_input::{GenerationInput, NoiseContext};
use crate::generation_stage::{
    GenerationStage, IN_FLIGHT_PER_THREAD, SchedulerConfig, available_threads,
};
use crate::plan_dimensions::{DimensionDecorations, DimensionPlans};

#[derive(Component)]
pub struct WorldGeneration<D: Decoration> {
    link: Link<GenerationStage<D>>,
}

impl<D: Decoration> WorldGeneration<D> {
    pub async fn answered(&mut self) {
        self.link.answered().await;
    }
}

#[derive(Resource, Clone, Copy)]
pub(crate) struct GenerationThreads(pub(crate) NonZeroUsize);

pub(crate) fn build_world_generation<D: Decoration>(
    host: &mut World,
    label: Entity,
    build: &DimensionBuild<'_>,
    cell: &World,
) {
    let dimension = build.dimension.location();
    let Some(terrain) = host
        .get_resource::<DimensionPlans>()
        .and_then(|plans| plans.0.get(dimension))
        .map(|plan| {
            plan.terrain
                .context(build.type_config.min_y, build.type_config.section_count)
        })
    else {
        return;
    };
    let taken = host
        .get_resource_mut::<DimensionDecorations<D>>()
        .and_then(|mut decorations| decorations.take(dimension));
    let decoration = if let Some(decoration) = taken {
        decoration
    } else {
        let Some(decorations) = host.get_resource::<DimensionDecorations<D>>() else {
            error!(%dimension, "the dimension has a plan but no decorations; it will generate nothing");
            return;
        };
        let Some(decoration) = decorations.plan_again(host, build) else {
            return;
        };
        decoration
    };
    let context = NoiseContext {
        terrain,
        structures: cell.get_resource::<SeedMap>().map(SeedMap::shared),
        decoration,
    };
    let first = build.type_config.min_y >> SectionPos::BITS;
    let count = i32::try_from(build.type_config.section_count).unwrap_or(0);
    let threads = host
        .get_resource::<GenerationThreads>()
        .map_or_else(available_threads, |threads| threads.0);
    let config = SchedulerConfig {
        max_in_flight: threads.get().saturating_mul(IN_FLIGHT_PER_THREAD),
        num_threads: threads,
        ..SchedulerConfig::default()
    };
    let rows = first..first.saturating_add(count);
    let Ok(mut entity) = host.get_entity_mut(label) else {
        return;
    };
    if let Err(claimed) = claim_generation(&mut entity) {
        error!(dimension = %build.dimension.location(), "{claimed}");
        host.write_message(AppExit::error());
        return;
    }
    let mut link = Link::new(GenerationStage::new(config, rows), Placement::Thread);
    link.send(GenerationInput::Context(Box::new(context)));
    entity.insert(WorldGeneration { link });
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the view list allocates only when the views change, as it moves into the generation link"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
pub(crate) fn request_world_columns<D: Decoration>(
    mut generation: Query<(&mut WorldGeneration<D>, &mut ColumnRequests)>,
) {
    for (mut generation, mut requests) in &mut generation {
        for want in requests.take_wanted() {
            generation.link.send(GenerationInput::Want {
                column: want.column,
                pin: want.pin,
            });
        }
        if let Some(views) = requests.take_changed_views() {
            generation
                .link
                .send(GenerationInput::Views(views.collect()));
        }
    }
}

pub(crate) fn collect_world_columns<D: Decoration>(
    mut generation: Query<(&mut WorldGeneration<D>, &mut ColumnAnswers)>,
) {
    for (mut generation, mut answers) in &mut generation {
        answers.extend(generation.link.outputs());
    }
}
