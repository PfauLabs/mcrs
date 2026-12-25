use bevy_app::AppExit;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::world::World;
use bevy_tasks::AsyncComputeTaskPool;
use mcrs_engine_link::{Link, Placement};
use mcrs_minecraft_engine_generation::{ColumnAnswers, ColumnRequests, claim_generation};
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_voxel::SectionPos;
use tracing::error;

use crate::generation_input::GenerationInput;
use crate::generation_stage::GenerationStage;
use crate::plan_dimensions::DimensionPlans;
use mcrs_minecraft_core::Baked;

#[derive(Component)]
pub struct WorldGeneration {
    link: Link<GenerationStage>,
}

impl WorldGeneration {
    pub async fn answered(&mut self) {
        self.link.answered().await;
    }
}

#[derive(Resource, Clone, Copy)]
pub(crate) struct ReleasableColumns(pub(crate) usize);

pub(crate) fn build_world_generation(
    host: &mut World,
    label: Entity,
    build: &DimensionBuild<'_>,
    _cell: &World,
) {
    let Some(worldgen) = host
        .get_resource::<Baked<DimensionPlans>>()
        .and_then(|plans| plans.0.get(build.dimension.location()))
        .cloned()
    else {
        return;
    };
    let first = build.type_config.min_y >> SectionPos::BITS;
    let count = i32::try_from(build.type_config.section_count).unwrap_or(0);
    let rows = first..first.saturating_add(count);
    let releasable = host.get_resource::<ReleasableColumns>().copied();
    let Ok(mut entity) = host.get_entity_mut(label) else {
        return;
    };
    if let Err(claimed) = claim_generation(&mut entity) {
        error!(dimension = %build.dimension.location(), "{claimed}");
        host.write_message(AppExit::error());
        return;
    }
    let Some(pool) = AsyncComputeTaskPool::try_get() else {
        error!(dimension = %build.dimension.location(), "the async compute pool is not set up, so the dimension does not generate");
        host.write_message(AppExit::error());
        return;
    };
    let mut stage = GenerationStage::new(pool, rows);
    if let Some(bound) = releasable {
        stage.bound_releasable(bound.0);
    }
    stage.report_as(build.dimension.location().to_string());
    let mut link = Link::new(stage, Placement::Thread);
    link.send(GenerationInput::Context(Box::new(worldgen)));
    entity.insert(WorldGeneration { link });
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the view list and the centre list allocate only when they change, as they move into the generation link"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(2))]
pub(crate) fn request_world_columns(
    mut generation: Query<(&mut WorldGeneration, &mut ColumnRequests)>,
) {
    for (mut generation, mut requests) in &mut generation {
        for want in requests.take_wanted() {
            generation.link.send(GenerationInput::Want {
                column: want.column,
                pin: want.pin,
            });
        }
        if let Some(coverage) = requests.take_changed_interest() {
            generation.link.send(GenerationInput::Views {
                views: requests.views().collect(),
                coverage,
            });
        }
        if let Some(centres) = requests.take_changed_centres() {
            generation
                .link
                .send(GenerationInput::Centres(centres.collect()));
        }
    }
}

pub(crate) fn collect_world_columns(
    mut generation: Query<(&mut WorldGeneration, &mut ColumnAnswers)>,
) {
    for (mut generation, mut answers) in &mut generation {
        answers.extend(generation.link.outputs());
    }
}
