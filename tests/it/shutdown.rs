use bevy_app::{App, Update};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Local, Res};
use mcrs_minecraft_client_column::Columns;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_session::{
    ChunkCacheCenter, ChunkCacheRadius, CurrentDimension, JoinedGame, PendingTeleports,
};
use mcrs_minecraft_engine_channel::ShutdownRequest;
use mcrs_minecraft_engine_server::{BoundAddress, DimensionWorldsPlugin};
use mcrs_minecraft_network::join::ServerProfile;
use mcrs_minecraft_profile::offline_player_uuid;
use mcrs_minecraft_registries::{ClientPacks, CurrentRegistries, Registries};
use mcrs_minecraft_registry_fixtures::{sent_by, test_registries};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_save::{WorldGenSettings, player_dat_path, write_world_gen_settings};
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_world_preset::world_preset::WorldPreset;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use crate::support::{
    JOIN_TIMEOUT, assert_session_registries, drive_client_until_joined, joining_client,
};

fn scratch_world() -> PathBuf {
    let world = std::env::temp_dir().join(format!("mcrs-shutdown-{}", std::process::id()));
    std::fs::create_dir_all(&world).unwrap();
    let presets = test_registries().registry::<WorldPreset>().unwrap();
    let normal = presets
        .by_name(&ResourceLocationBuf::read("minecraft:normal").unwrap())
        .and_then(|id| presets.get(id))
        .unwrap();
    write_world_gen_settings(
        &world,
        &WorldGenSettings {
            seed: 0,
            dimensions: normal.dimensions.clone(),
            bonus_chest: false,
            generate_structures: true,
            legacy_custom_options: None,
        },
        test_registries(),
    )
    .unwrap();
    world
}

type Contents = BTreeMap<String, (Vec<String>, Vec<(String, Vec<u16>)>)>;

fn contents(set: &Registries, registries: &[String]) -> Contents {
    registries
        .iter()
        .map(|registry| {
            let key = ResourceLocationBuf::read(registry).unwrap();
            let names = set
                .names_of(&key)
                .map(|names| names.iter().map(ToString::to_string).collect())
                .unwrap_or_default();
            let tags = set
                .tags_of(key.as_location())
                .map(|tags| {
                    tags.map(|(name, members)| (name.to_string(), members.to_vec()))
                        .collect()
                })
                .unwrap_or_default();
            (registry.clone(), (names, tags))
        })
        .collect()
}

struct ServerRegistries {
    synced: usize,
    contents: Contents,
    named: Vec<String>,
}

fn report_registries(server: &mut App) -> mpsc::Receiver<ServerRegistries> {
    let (report, reported) = mpsc::channel();
    server.add_systems(
        Update,
        move |registries: Option<Res<CurrentRegistries>>, mut sent: Local<bool>| {
            let Some(registries) = registries else {
                return;
            };
            if std::mem::replace(&mut *sent, true) {
                return;
            }
            let received = sent_by(&registries, ClientPacks::Unknown);
            let named: Vec<String> = received
                .registries
                .iter()
                .map(|(registry, _)| registry.to_string())
                .chain(
                    received
                        .tags
                        .iter()
                        .map(|(registry, _)| registry.to_string()),
                )
                .collect();
            report
                .send(ServerRegistries {
                    synced: received.registries.len(),
                    contents: contents(&registries, &named),
                    named,
                })
                .ok();
        },
    );
    reported
}

fn assert_the_client_holds_the_session(
    client: &App,
    connection: Entity,
    server: &ServerRegistries,
) {
    let world = client.world();
    let profile = world.get::<ServerProfile>(connection).unwrap();
    assert_eq!(profile.username, "mcrs_test");
    assert_eq!(profile.id, offline_player_uuid("mcrs_test"));

    assert!(server.synced > 0, "the server syncs no registry");
    assert!(
        server
            .named
            .iter()
            .any(|registry| registry == "minecraft:worldgen/biome"),
        "the server syncs biomes"
    );
    assert_eq!(
        contents(world.resource::<CurrentRegistries>(), &server.named),
        server.contents,
        "the client holds the names, id order and tags the server holds"
    );

    let joined = world.get::<JoinedGame>(connection).unwrap();
    assert!(!joined.dimensions.is_empty());
    let current = world.get::<CurrentDimension>(connection).unwrap();
    assert!(current.key.as_str().starts_with("minecraft:"));

    assert!(
        world
            .get::<PendingTeleports>(connection)
            .is_some_and(|teleports| !teleports.0.is_empty()),
        "no teleport arrived for the client to confirm"
    );
    assert!(world.get::<ChunkCacheCenter>(connection).is_some());
    assert!(world.get::<ChunkCacheRadius>(connection).is_some());
    let store = world.resource::<ColumnStore>();
    assert!(
        store.extent().is_some(),
        "the login named a dimension type with a height"
    );
    assert!(!store.is_empty(), "no column reached the store");

    assert_session_registries(client, connection);
}

#[test]
fn a_joined_client_holds_the_session_and_a_shutdown_request_saves_and_stops_the_server() {
    let world = scratch_world();
    let mut server = App::new();
    let mut plugins = MinecraftServerPlugins::embedded();
    plugins.worlds = DimensionWorldsPlugin {
        world: Some(world.clone()),
        ..Default::default()
    };
    server.add_plugins(plugins);
    let address = server.world().resource::<BoundAddress>().0;
    assert!(address.ip().is_loopback(), "embedded server left loopback");
    let reported = report_registries(&mut server);

    let requested = Arc::new(AtomicBool::new(false));
    let request = requested.clone();
    server.add_systems(
        Update,
        move |mut requests: MessageWriter<ShutdownRequest>| {
            if request.load(Ordering::Relaxed) {
                requests.write(ShutdownRequest);
            }
        },
    );
    let (exited_send, exited) = mpsc::channel();
    let server_thread = mcrs_minecraft_engine_server::spawn_server_thread(server, move |app| {
        exited_send
            .send(mcrs_minecraft_engine_server::run_server_loop(app))
            .ok();
    })
    .unwrap();

    let mut client = joining_client(address, 2);
    let Some(connection) = drive_client_until_joined(&mut client, true) else {
        panic!("the client never reached the play state within {JOIN_TIMEOUT:?}");
    };
    let player_file = player_dat_path(&world, offline_player_uuid("mcrs_test"));
    assert!(!player_file.exists(), "saved before the shutdown");

    requested.store(true, Ordering::Relaxed);
    exited
        .recv_timeout(Duration::from_secs(30))
        .expect("the server exits by itself after the request");
    server_thread.join().unwrap();

    assert!(player_file.exists(), "{} is missing", player_file.display());
    let level = mcrs_minecraft_save::read_level_dat(&world)
        .expect("the shutdown writes the level the next run reads");
    assert!(level.time >= 0);
    mcrs_minecraft_save::read_weather(&world).expect("the shutdown writes the weather");
    mcrs_minecraft_save::read_game_rules(&world).expect("the shutdown writes the game rules");
    mcrs_minecraft_save::read_world_clocks(&world).expect("the shutdown writes the clocks");
    std::fs::remove_dir_all(world).unwrap();

    let server_registries = reported
        .try_recv()
        .expect("the server read its registries once they existed");
    assert_the_client_holds_the_session(&client, connection, &server_registries);
}
