use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::world::World;
use bevy_tasks::AsyncComputeTaskPool;
use mcrs_engine_link::Link;
use mcrs_minecraft_engine_cells::GenerationClaim;
use mcrs_minecraft_engine_dimensions::GeneratorFailure;
use mcrs_minecraft_engine_generation::{ColumnAnswers, ColumnRequests};
use mcrs_minecraft_engine_world::StageHosts;

use crate::generation_input::GenerationInput;
use crate::generation_stage::GenerationStage;
use crate::plan_dimensions::{NOISE, NoisePlan};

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

pub(crate) fn attach(
    host: &mut World,
    label: Entity,
    dimension: &mut World,
) -> Result<(), GeneratorFailure> {
    let failure = |text: &str| GeneratorFailure::new(NOISE, text);
    let NoisePlan {
        worldgen,
        rows,
        report_as,
    } = dimension
        .remove_resource::<NoisePlan>()
        .ok_or_else(|| failure("the plan is not built"))?;
    let pool = AsyncComputeTaskPool::try_get()
        .ok_or_else(|| failure("the async compute pool is not set up"))?;
    let mut stage = GenerationStage::new(pool, rows);
    if let Some(bound) = host.get_resource::<ReleasableColumns>() {
        stage.bound_releasable(bound.0);
    }
    stage.report_as(report_as);
    let mut link = Link::new(stage, StageHosts::of(host).cells);
    link.send(GenerationInput::Context(Box::new(worldgen)));
    host.get_entity_mut(label)
        .map_err(|error| GeneratorFailure::new(NOISE, error))?
        .insert((GenerationClaim, WorldGeneration { link }));
    Ok(())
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
