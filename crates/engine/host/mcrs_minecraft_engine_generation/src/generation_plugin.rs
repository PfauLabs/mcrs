use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Query, ResMut, SystemSet, any_with_component};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_cells::{DimCells, TickDimensions, TickDimensionsSet};

use crate::column_answers::ColumnAnswers;
use crate::column_requests::ColumnRequests;

#[derive(Clone, Copy, Debug, Default)]
pub struct GenerationPlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GenerationSet {
    Deliver,
    Route,
}

impl Plugin for GenerationPlugin {
    fn build(&self, app: &mut App) {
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
        for ask in cells.take_generation_asks(label) {
            requests.ask(ask.cell, ask.column, ask.pin);
        }
    }
}

fn deliver_generated_columns(
    mut cells: ResMut<DimCells>,
    mut generation: Query<(&mut ColumnRequests, &mut ColumnAnswers)>,
) {
    for (mut requests, mut answers) in &mut generation {
        if answers.is_empty() {
            continue;
        }
        for answer in answers.drain_in_column_order() {
            let Some(askers) = requests.take_askers(answer.column) else {
                continue;
            };
            let Some((last, rest)) = askers.split_last() else {
                continue;
            };
            for &cell in rest {
                cells.deliver_generated(cell, answer.clone());
            }
            cells.deliver_generated(*last, answer);
        }
    }
}
