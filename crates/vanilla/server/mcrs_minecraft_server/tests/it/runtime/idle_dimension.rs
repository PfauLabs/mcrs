use std::sync::mpsc;

use bevy_app::{App, First, Plugin};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use mcrs_minecraft_dimension_key::dimension_keys::THE_NETHER;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_protocol::uuid::Uuid;

use crate::host_app::{self, PlayServer};

#[derive(Resource, Clone)]
struct Record(mpsc::Sender<Shared>);

impl Plugin for Record {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.clone());
        app.add_systems(First, record);
    }
}

#[derive(Debug, PartialEq)]
struct Shared {
    time: GameTime,
    weather: Weather,
    rules: GameRules,
}

fn record(time: Res<GameTime>, weather: Res<Weather>, rules: Res<GameRules>, ticks: Res<Record>) {
    let _ = ticks.0.send(Shared {
        time: *time,
        weather: *weather,
        rules: rules.clone(),
    });
}

#[test]
fn a_dimension_that_slept_holds_the_values_of_the_host_in_the_first_tick_of_a_player() {
    let mut app = host_app::make_host_app();
    let (recorded, ticks) = mpsc::channel();
    app.add_dimension_plugin_to(THE_NETHER, Record(recorded));
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_nether", "minecraft:the_nether"),
        ],
        &[],
        0,
    );
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    let _ = server.ticks_all(5);

    let weather = Weather {
        rain_ticks: 100,
        raining: true,
        ..Weather::default()
    };
    let mut rules = GameRules::default();
    rules.set(GameRule::RespawnRadius, 3);
    server.app.insert_resource(weather);
    server.app.insert_resource(rules.clone());
    server.app.insert_resource(GameTime(1_000));
    let _ = server.ticks_all(5);
    server.app.insert_resource(GameTime(2_000));
    let _ = server.join_in(nether, Uuid::from_u128(1), "arriving");

    let woken = ticks
        .try_iter()
        .find(|tick| tick.time != GameTime::default());
    assert_eq!(
        woken,
        Some(Shared {
            time: GameTime(2_000),
            weather,
            rules,
        })
    );
}
