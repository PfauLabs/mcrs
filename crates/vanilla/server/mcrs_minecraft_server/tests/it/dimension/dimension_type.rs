use std::collections::HashMap;

use crate::support::test_registries;
use bevy_app::App;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_job_fixtures::{DimensionJobs, JobPoint};
use mcrs_minecraft_engine_dimension::{
    DimensionTypeConfig, DimensionTypeId, HasSkyLight, HasWeather,
};
use mcrs_minecraft_engine_dimensions::{ListedRecipe, RecipeSource, StartList};
use mcrs_minecraft_engine_session::PlayerSessionCounter;
use mcrs_minecraft_engine_shared::InboundPlayerSpawn;
use mcrs_minecraft_save::StartDimensions;
use mcrs_minecraft_vanilla_worldgen_noise::NoiseWorldgenPlugin;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::dimension::DimensionEntries;
use mcrs_minecraft_world_preset::world_preset::WorldPreset;

use crate::support::{row, rows_hold};
use crate::{host_app, support};

fn host_spawning(dimensions: &DimensionEntries) -> App {
    let mut app = host_app::make_host_app();
    app.init_resource::<PlayerSessionCounter>();
    app.init_resource::<mcrs_minecraft_engine_session::SessionAnchors>();
    app.add_message::<InboundPlayerSpawn>();
    app.add_plugins(NoiseWorldgenPlugin::default());
    let listed = support::baked(dimensions, test_registries())
        .into_iter()
        .map(|(key, entry)| {
            let source = RecipeSource::ServerList;
            (key, ListedRecipe { source, entry })
        });
    app.insert_resource(StartList::new(listed, StartDimensions::new()));
    for (key, _) in support::baked(dimensions, test_registries()) {
        DimensionJobs::add_to(
            &mut app,
            key.as_str().parse().expect("a valid dimension id"),
        );
    }
    host_app::drive_to_playing(&mut app);
    host_app::carry_out_orders_until(&mut app, |app| support::start_list_is_open(app));
    app
}

struct Spawned {
    config: Option<DimensionTypeConfig>,
    dimension_type: Option<DimensionTypeId>,
    has_sky: bool,
    has_weather: bool,
}

fn spawned_in<'a>(app: &mut App, keys: &[&'a str]) -> HashMap<&'a str, Spawned> {
    let jobs = app.world().resource::<DimensionJobs>();
    let asked: Vec<_> = keys
        .iter()
        .map(|&key| {
            let dimension = key.parse().expect("a valid dimension id");
            let answer = jobs.send(&dimension, JobPoint::TickEnd, |world| Spawned {
                config: world
                    .query::<&DimensionTypeConfig>()
                    .single(world)
                    .ok()
                    .copied(),
                dimension_type: world
                    .query::<&DimensionTypeId>()
                    .single(world)
                    .ok()
                    .copied(),
                has_sky: world.query::<&HasSkyLight>().iter(world).count() == 1,
                has_weather: world.query::<&HasWeather>().iter(world).count() == 1,
            });
            (
                key,
                answer.expect("the dimension runs the jobs of the test"),
            )
        })
        .collect();
    app.update();
    asked
        .into_iter()
        .map(|(key, answer)| (key, answer.take().expect("the dimension ran its tick")))
        .collect()
}

fn run_jobs_in(app: &mut App, keys: &[&str]) {
    for key in keys {
        DimensionJobs::add_to(app, key.parse().expect("a valid dimension id"));
    }
}

fn a_dimension_named_unlike_its_type_spawns_with_its_entry_type(
    app: &mut App,
    spawned: &HashMap<&str, Spawned>,
) {
    let overworld = host_app::label_of(app, "minecraft:overworld");

    let config = spawned["minecraft:overworld"]
        .config
        .expect("one dimension in its world");
    assert_eq!((config.min_y, config.height), (0, 128));
    assert_eq!(config.section_count, 8);

    let login = host_app::join(app, overworld, Vec::new().into());
    assert_eq!(
        login.player_spawn_info.dimension_type_id.number(),
        support::dimension_type("minecraft:beta").number(),
        "the login names the beta type, not the type that shares the dimension's name"
    );
}

fn every_shipped_preset_dimension_spawns_with_its_entry_type(
    name: &str,
    dimensions: &DimensionEntries,
    held: &HashMap<&str, Spawned>,
) {
    let types = test_registries()
        .registry::<DimensionTypeFile>()
        .expect("the dimension types are loaded");
    for (key, entry) in support::baked(dimensions, test_registries()) {
        let held = &held[key.as_str()];
        let spawned = held.dimension_type.expect("one dimension in its world");
        let has_sky = held.has_sky;
        assert_eq!(spawned.0, entry.dimension_type, "{name}: {key}");
        assert_eq!(
            has_sky,
            types.values()[entry.dimension_type.index()].has_skylight,
            "{name}: {key}"
        );
    }
}

fn every_join_into_a_dimension_sends_the_type_of_its_entry(app: &mut App) {
    let overworld = host_app::label_of(app, "minecraft:overworld");
    host_app::enqueue_spawn(app, "test:nether", "minecraft:the_nether");
    host_app::enqueue_spawn(app, "minecraft:the_end", "minecraft:the_end");
    crate::host_app::spawn_enqueued(app);
    let nether = host_app::label_of(app, "test:nether");
    let end = host_app::label_of(app, "minecraft:the_end");

    let numbers: Vec<u16> = [overworld, nether, end, overworld]
        .into_iter()
        .map(|label| {
            host_app::join(app, label, Vec::new().into())
                .player_spawn_info
                .dimension_type_id
                .number()
        })
        .collect();
    assert_eq!(
        numbers,
        [
            support::dimension_type("minecraft:beta").number(),
            support::dimension_type("minecraft:the_nether").number(),
            support::dimension_type("minecraft:the_end").number(),
            support::dimension_type("minecraft:beta").number(),
        ]
    );
}

fn presets_spawn_their_dimensions_with_their_entry_types(
    failed: &mut Vec<String>,
    include: impl Fn(&str) -> bool,
) {
    let presets = test_registries().registry::<WorldPreset>().unwrap();
    assert!(presets.values().len() > 1, "the shipped presets are loaded");

    let mut ran = false;
    for (_, name, _) in presets.iter() {
        let name = name.as_str();
        if !include(name) {
            continue;
        }
        ran = true;
        let mut dimensions = support::preset(name);
        for entry in dimensions.values_mut() {
            if entry.generator == ChunkGenerator::Debug {
                entry.generator = support::flat_without_layers();
            }
        }
        let mut app = host_spawning(&dimensions);
        let keys: Vec<String> = support::baked(&dimensions, test_registries())
            .into_iter()
            .map(|(key, _)| key.as_str().to_owned())
            .collect();
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let spawned = spawned_in(&mut app, &keys);
        row(
            failed,
            &format!("{name} spawns each dimension with its entry type"),
            || {
                every_shipped_preset_dimension_spawns_with_its_entry_type(
                    name,
                    &dimensions,
                    &spawned,
                );
            },
        );
        if name == "minecraft:beta" {
            row(
                failed,
                "a dimension named unlike its type spawns with its entry type",
                || a_dimension_named_unlike_its_type_spawns_with_its_entry_type(&mut app, &spawned),
            );
            row(
                failed,
                "every join into a dimension sends the type of its entry",
                || every_join_into_a_dimension_sends_the_type_of_its_entry(&mut app),
            );
        }
    }
    assert!(ran, "no shipped preset was selected");
}

#[test]
fn dimensions_take_the_types_of_their_preset() {
    let mut failed = Vec::new();
    presets_spawn_their_dimensions_with_their_entry_types(&mut failed, |name| {
        name == "minecraft:beta"
    });
    dimensions_on_a_bare_host_have_the_sections_and_weather_of_their_type(&mut failed);
    rows_hold(failed);
}

mod exhaustive {
    #[test]
    fn every_other_preset_spawns_its_dimensions_with_their_entry_types() {
        let mut failed = Vec::new();
        super::presets_spawn_their_dimensions_with_their_entry_types(&mut failed, |name| {
            name != "minecraft:beta"
        });
        crate::support::rows_hold(failed);
    }
}

fn dimensions_on_a_bare_host_have_the_sections_and_weather_of_their_type(failed: &mut Vec<String>) {
    let bounds = [
        ("minecraft:beta", 128, 0, 8, 0),
        ("minecraft:overworld", 384, -64, 24, -4),
        ("minecraft:the_nether", 256, 0, 16, 0),
    ];
    let weather = [
        ("minecraft:overworld", "minecraft:overworld", true),
        ("minecraft:the_end", "minecraft:the_end", false),
        ("test:end_like", "minecraft:the_end", true),
        ("minecraft:the_nether", "minecraft:the_nether", false),
    ];
    let weather_of_another_type_under_a_used_key =
        [("minecraft:the_end", "minecraft:overworld", false)];

    let mut app = host_app::make_host_app();
    let bound_keys: Vec<String> = (0..bounds.len())
        .map(|index| format!("test:bounds_{index}"))
        .collect();
    let keys: Vec<&str> = bound_keys
        .iter()
        .map(String::as_str)
        .chain(weather.map(|(key, ..)| key))
        .collect();
    run_jobs_in(&mut app, &keys);
    for (index, (dimension_type, ..)) in bounds.iter().enumerate() {
        host_app::enqueue_spawn(&mut app, &bound_keys[index], dimension_type);
    }
    for (key, dimension_type, _) in weather {
        host_app::enqueue_spawn(&mut app, key, dimension_type);
    }
    crate::host_app::spawn_enqueued(&mut app);
    let spawned = spawned_in(&mut app, &keys);

    for (index, (dimension_type, height, min_y, sections, min_section)) in
        bounds.into_iter().enumerate()
    {
        row(
            failed,
            &format!("{dimension_type} gives vanilla sections"),
            || {
                let config = spawned[bound_keys[index].as_str()]
                    .config
                    .expect("one dimension in its world");
                assert_eq!(
                    (config.height, config.min_y, config.section_count),
                    (height, min_y, sections),
                    "{dimension_type}"
                );
                assert_eq!(config.min_y >> 4, min_section, "{dimension_type}");
            },
        );
    }
    for (key, dimension_type, expected) in weather {
        row(
            failed,
            &format!("{key} of type {dimension_type} has weather"),
            || assert_has_weather(&spawned, key, dimension_type, expected),
        );
    }

    for (key, dimension_type, expected) in weather_of_another_type_under_a_used_key {
        let mut apart = host_app::make_host_app();
        run_jobs_in(&mut apart, &[key]);
        host_app::enqueue_spawn(&mut apart, key, dimension_type);
        crate::host_app::spawn_enqueued(&mut apart);
        let spawned = spawned_in(&mut apart, &[key]);
        row(
            failed,
            &format!("{key} of type {dimension_type} has weather"),
            || assert_has_weather(&spawned, key, dimension_type, expected),
        );
    }
}

fn assert_has_weather(
    spawned: &HashMap<&str, Spawned>,
    key: &str,
    dimension_type: &str,
    expected: bool,
) {
    let has_weather = spawned[key].has_weather;
    assert_eq!(has_weather, expected, "{key} of type {dimension_type}");
}
