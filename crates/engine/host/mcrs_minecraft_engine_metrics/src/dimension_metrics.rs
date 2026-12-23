use bevy_app::{App, Last, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::system::{Query, ResMut};
use mcrs_metrics::Page;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_cells::{DimensionLoad, DimensionStat, DimensionStats};
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::exporter::CollectMetrics;

pub struct DimensionMetricsPlugin;

impl Plugin for DimensionMetricsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DimensionStats>();
        app.add_systems(
            Last,
            write_dimensions
                .in_set(CollectMetrics)
                .run_if(resource_exists::<Page>),
        );
    }
}

type LoadGauge = (&'static str, &'static str, fn(&DimensionLoad) -> usize);

const LOAD: [LoadGauge; 6] = [
    (
        "mcrs_dimension_ecs_entities",
        "ECS entities of the dimension world: game entities, sections, columns, resources and observers.",
        |load| load.ecs_entities,
    ),
    ("mcrs_dimension_columns", "Loaded columns.", |load| {
        load.columns
    }),
    ("mcrs_dimension_sections", "Loaded sections.", |load| {
        load.sections
    }),
    (
        "mcrs_dimension_store_columns",
        "Columns between the dimension and its store.",
        |load| load.store_columns,
    ),
    (
        "mcrs_dimension_wanted_columns",
        "Columns that the dimension has to load or make.",
        |load| load.wanted_columns,
    ),
    (
        "mcrs_dimension_failed_columns",
        "Columns that did not load.",
        |load| load.failed_columns,
    ),
];

fn write_dimensions(
    mut stats: ResMut<DimensionStats>,
    keys: Query<&ResourceKeyBuf<DimensionKey>>,
    mut page: ResMut<Page>,
) {
    let named = || {
        stats
            .iter()
            .filter_map(|(label, stat)| Some((keys.get(label).ok()?.as_str(), stat)))
    };
    let mut ticks = page.histogram(
        "mcrs_dimension_tick_seconds",
        "Time of one tick of the dimension. An idle dimension skips its tick and adds no sample.",
    );
    for (dimension, DimensionStat { ticks: times, .. }) in named() {
        ticks.buckets(&[("dimension", dimension)], times);
    }
    let loads = || named().filter_map(|(dimension, stat)| Some((dimension, stat.load.as_ref()?)));
    let mut entities = page.gauge(
        "mcrs_dimension_minecraft_entities",
        "Entities of the game in the dimension by type. The sum over the types is the number of all.",
    );
    for (dimension, load) in loads() {
        for (entity_type, &count) in &load.minecraft_entities {
            entities.sample(
                &[
                    ("dimension", dimension),
                    ("type", entity_type.as_static_str()),
                ],
                count,
            );
        }
    }
    for (name, help, value) in LOAD {
        let mut gauge = page.gauge(name, help);
        for (dimension, load) in loads() {
            gauge.sample(&[("dimension", dimension)], value(load));
        }
    }
    stats.ask_load();
}
