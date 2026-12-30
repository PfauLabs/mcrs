use crate::support::test_registries;
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_cells::OpenListedDimensions;
use mcrs_minecraft_engine_dimension::{
    DimensionTypeConfig, DimensionTypeId, HasSkyLight, HasWeather,
};
use mcrs_minecraft_engine_dimensions::{ListedRecipe, RecipeSource, StartList};
use mcrs_minecraft_engine_server::DimensionAssetsPlugin;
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
    app.add_plugins((DimensionAssetsPlugin, NoiseWorldgenPlugin::default()));
    let listed = support::baked(dimensions, test_registries())
        .into_iter()
        .map(|(key, entry)| {
            let source = RecipeSource::ServerList;
            (key, ListedRecipe { source, entry })
        });
    app.insert_resource(StartList::new(listed, StartDimensions::new()));
    host_app::finish(&mut app);
    app.world_mut().write_message(OpenListedDimensions);
    host_app::carry_out_orders_until(&mut app, |app| support::start_list_is_open(app));
    app
}

fn in_world<T>(app: &mut App, label: Entity, read: impl FnOnce(&mut World) -> T) -> T {
    read(crate::host_app::world(app, label))
}

fn config_of(app: &mut App, label: Entity) -> DimensionTypeConfig {
    in_world(app, label, |world| {
        *world
            .query::<&DimensionTypeConfig>()
            .single(world)
            .expect("one dimension in its world")
    })
}

fn a_dimension_named_unlike_its_type_spawns_with_its_entry_type(app: &mut App) {
    let overworld = host_app::label_of(app, "minecraft:overworld");

    let config = config_of(app, overworld);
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
    app: &mut App,
) {
    let types = test_registries()
        .registry::<DimensionTypeFile>()
        .expect("the dimension types are loaded");
    for (key, entry) in support::baked(dimensions, test_registries()) {
        let label = host_app::label_of(app, key.as_str());
        let (spawned, has_sky) = in_world(app, label, |world| {
            let spawned = *world
                .query::<&DimensionTypeId>()
                .single(world)
                .expect("one dimension in its world");
            let has_sky = world.query::<&HasSkyLight>().iter(world).count() == 1;
            (spawned, has_sky)
        });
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
    assert!(presets.len() > 1, "the shipped presets are loaded");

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
        row(
            failed,
            &format!("{name} spawns each dimension with its entry type"),
            || {
                every_shipped_preset_dimension_spawns_with_its_entry_type(
                    name,
                    &dimensions,
                    &mut app,
                );
            },
        );
        if name == "minecraft:beta" {
            row(
                failed,
                "a dimension named unlike its type spawns with its entry type",
                || a_dimension_named_unlike_its_type_spawns_with_its_entry_type(&mut app),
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
    for (index, (dimension_type, ..)) in bounds.iter().enumerate() {
        host_app::enqueue_spawn(&mut app, &format!("test:bounds_{index}"), dimension_type);
    }
    for (key, dimension_type, _) in weather {
        host_app::enqueue_spawn(&mut app, key, dimension_type);
    }
    crate::host_app::spawn_enqueued(&mut app);

    for (index, (dimension_type, height, min_y, sections, min_section)) in
        bounds.into_iter().enumerate()
    {
        row(
            failed,
            &format!("{dimension_type} gives vanilla sections"),
            || {
                let label = host_app::label_of(&app, &format!("test:bounds_{index}"));
                let config = config_of(&mut app, label);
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
            || assert_has_weather(&mut app, key, dimension_type, expected),
        );
    }

    for (key, dimension_type, expected) in weather_of_another_type_under_a_used_key {
        let mut apart = host_app::make_host_app();
        host_app::enqueue_spawn(&mut apart, key, dimension_type);
        crate::host_app::spawn_enqueued(&mut apart);
        row(
            failed,
            &format!("{key} of type {dimension_type} has weather"),
            || assert_has_weather(&mut apart, key, dimension_type, expected),
        );
    }
}

fn assert_has_weather(app: &mut App, key: &str, dimension_type: &str, expected: bool) {
    let label = host_app::label_of(app, key);
    let has_weather = in_world(app, label, |world| {
        world.query::<&HasWeather>().iter(world).count() == 1
    });
    assert_eq!(has_weather, expected, "{key} of type {dimension_type}");
}
