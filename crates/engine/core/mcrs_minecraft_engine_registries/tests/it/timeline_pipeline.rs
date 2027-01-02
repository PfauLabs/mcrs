use bevy_app::App;
use mcrs_minecraft_datapack::PACKS_ROOT;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::DimensionAttributes;
use mcrs_minecraft_dimension_key::registry_keys::{Dimension, DimensionType};
use mcrs_minecraft_environment::{ClockTime, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::Timeline;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_resource_id::{Resolve, Resolver};

use mcrs_minecraft_registry_fixtures::tag_members;

const OVERWORLD_CLOCK: &str = "minecraft:overworld";

fn overworld_clock(app: &App) -> Id<WorldClock> {
    app.world()
        .resource::<CurrentRegistries>()
        .id(&OVERWORLD_CLOCK.parse().unwrap())
        .expect("the overworld clock is registered")
}

fn members(app: &App, tag: &str) -> Vec<String> {
    let mut names = tag_members::<Timeline>(app.world().resource::<CurrentRegistries>(), tag);
    names.sort();
    names
}

pub fn the_timeline_tags_resolve_through_universal(app: &App) {
    assert_eq!(
        members(app, "minecraft:in_overworld"),
        [
            "minecraft:day",
            "minecraft:early_game",
            "minecraft:moon",
            "minecraft:villager_schedule",
        ]
    );
    assert_eq!(
        members(app, "minecraft:in_nether"),
        ["minecraft:villager_schedule"]
    );
    assert_eq!(
        members(app, "minecraft:in_end"),
        ["minecraft:villager_schedule"]
    );
}

pub fn every_dimension_builds_its_environment_from_its_tag(app: &App) {
    let set = app.world().resource::<CurrentRegistries>();
    let environment = |name: &str| {
        let dimension = ResourceKeyBuf::<Dimension>::from_location(name.parse().unwrap());
        DimensionAttributes::of_dimension(
            set,
            &dimension,
            set.id::<DimensionType>(&name.parse().unwrap())
                .unwrap_or_else(|error| panic!("{name}: {error}")),
        )
        .ok()
    };

    for id in [
        "minecraft:overworld",
        "minecraft:overworld_caves",
        "minecraft:the_nether",
        "minecraft:the_end",
    ] {
        assert!(environment(id).is_some(), "{id} has no environment");
    }

    let overworld = environment("minecraft:overworld").unwrap();
    let mut clocks = WorldClocks::default();
    clocks.insert(
        overworld_clock(app),
        ClockTime {
            total_ticks: 7,
            ..ClockTime::default()
        },
    );
    let mut ticks = Vec::new();
    overworld.clock_ticks(&clocks, &mut ticks);
    assert_eq!(ticks, [7]);

    let sky_light = mcrs_minecraft_environment_attribute::PlainAttribute::GameplaySkyLightLevel;
    assert!(overworld.plain_stack(sky_light).is_dynamic());

    let nether = environment("minecraft:the_nether").unwrap();
    assert!(!nether.plain_stack(sky_light).is_dynamic());
}

pub fn the_dimension_timelines_tag_round_trips_to_the_string_the_asset_holds(app: &App) {
    let set = app.world().resource::<CurrentRegistries>();
    let registry = set
        .registry::<DimensionTypeFile>()
        .expect("the dimension types are loaded");

    let mut seen = 0;
    for (id, rl, dimension_type) in registry.iter() {
        let pack = set
            .origin(id)
            .unwrap_or_else(|| panic!("{rl} has no pack"))
            .id();
        let path = format!("dimension_type/{}.json", rl.path());
        let bytes = match pack {
            "vanilla" => mcrs_minecraft_client_jar::vanilla_file(&path).unwrap(),
            pack => {
                let pack = pack.trim_start_matches("file/");
                std::fs::read(format!("assets/{PACKS_ROOT}/{pack}/minecraft/{path}")).unwrap()
            }
        };
        #[derive(serde::Deserialize)]
        struct Raw {
            timelines: Option<String>,
        }
        let raw: Raw = serde_json::from_slice(&bytes).unwrap();

        let synced = dimension_type.clone().synced().name(&**set).unwrap();
        let sent = serde_json::to_value(synced).unwrap();
        assert_eq!(
            sent.get("timelines").and_then(|v| v.as_str()),
            raw.timelines.as_deref(),
            "{rl} timelines must round-trip"
        );
        seen += 1;
    }
    assert_eq!(seen, 5);
}
