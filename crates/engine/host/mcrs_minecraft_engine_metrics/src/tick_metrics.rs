use bevy_app::{App, Last, Plugin};
use bevy_ecs::entity::Entities;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::system::{Res, ResMut};
use mcrs_metrics::Page;
use mcrs_minecraft_engine_tick::LoopStats;

use crate::exporter::CollectMetrics;

pub struct TickMetricsPlugin;

impl Plugin for TickMetricsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LoopStats>();
        app.add_systems(
            Last,
            write_tick
                .in_set(CollectMetrics)
                .run_if(resource_exists::<Page>),
        );
    }
}

fn write_tick(stats: Res<LoopStats>, entities: &Entities, mut page: ResMut<Page>) {
    let mut ticks = page.histogram(
        "mcrs_loop_seconds",
        "Time of the server loop by phase: the update of a tick, the work after it, and each pass between two ticks.",
    );
    for (phase, times) in [
        ("update", &stats.update),
        ("after_update", &stats.after_update),
        ("between_ticks", &stats.between_ticks),
    ] {
        ticks.buckets(&[("phase", phase)], times);
    }
    page.counter(
        "mcrs_skipped_ticks_total",
        "Ticks that the server dropped because it was more than two seconds behind.",
    )
    .value(stats.skipped_ticks);
    page.gauge(
        "mcrs_host_entities",
        "Entities of the main world: connections, sessions, dimensions and engine records.",
    )
    .value(entities.count_spawned());
}
