use bevy_app::{App, AppExit, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Query, ResMut, SystemSet, any_with_component};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_cells::{DimCells, GenerationClaim, TickDimensions, TickDimensionsSet};
use mcrs_minecraft_engine_dimensions::GeneratorTypes;
use tracing::error;

use crate::column_answers::ColumnAnswers;
use crate::column_requests::ColumnRequests;

#[derive(Clone, Copy, Debug, Default)]
pub struct GenerationPlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GenerationSet {
    Collect,
    Request,
    Deliver,
    Route,
}

impl Plugin for GenerationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GeneratorTypes>();
        app.register_required_components::<GenerationClaim, ColumnRequests>();
        app.register_required_components::<GenerationClaim, ColumnAnswers>();
        app.configure_sets(
            TickDimensions,
            (
                GenerationSet::Deliver.before(TickDimensionsSet::Tick),
                GenerationSet::Route.after(TickDimensionsSet::Tick),
            ),
        );
        app.add_systems(
            TickDimensions,
            (
                deliver_generated_columns.in_set(GenerationSet::Deliver),
                route_column_requests.in_set(GenerationSet::Route),
            )
                .run_if(any_with_component::<ColumnRequests>),
        );
    }

    fn finish(&self, app: &mut App) {
        let repeated = app
            .world()
            .get_resource::<GeneratorTypes>()
            .and_then(GeneratorTypes::repeated);
        if let Some(id) = repeated {
            error!(%id, "two plugins add one generator type");
            app.world_mut().write_message(AppExit::error());
        }
    }
}

fn route_column_requests(
    mut cells: ResMut<DimCells>,
    mut requests: Query<(Entity, &mut ColumnRequests)>,
) {
    for reported in cells.reported_views() {
        if let Ok((_, mut requests)) = requests.get_mut(reported.label) {
            requests.apply_view(reported.view);
        }
    }
    for (label, mut requests) in &mut requests {
        requests.apply_coverage(cells.take_coverage(label));
        for ask in cells.take_generation_asks(label) {
            requests.ask(ask.column, ask.pin, ask.kind);
        }
        for centres in cells.take_load_centres(label) {
            requests.set_centres(centres);
        }
    }
}

fn deliver_generated_columns(
    mut cells: ResMut<DimCells>,
    mut generation: Query<(Entity, &mut ColumnRequests, &mut ColumnAnswers)>,
) {
    for (label, mut requests, mut answers) in &mut generation {
        if answers.is_empty() {
            continue;
        }
        for answer in answers.drain_in_column_order() {
            if requests.forget_ask(answer.column).is_some() {
                cells.deliver_generated(label, answer);
            } else {
                cells.put_generated(label, answer);
            }
        }
    }
}
