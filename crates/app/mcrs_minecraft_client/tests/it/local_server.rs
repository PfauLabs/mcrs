use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use bevy::ecs::message::Messages;
use bevy::ecs::resource::IsResource;
use bevy::prelude::*;
use mcrs_minecraft_client_connection::LeaveRequest;
use mcrs_minecraft_client_local_server::test_support::{
    joined, offline_server, online_server_without_services, open, update_until,
};
use mcrs_minecraft_client_local_world::{
    LocalServer, LocalServerError, LocalServerStopped, LocalWorldOrigin, OpenLocalWorld,
};
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_shared::{
    DefaultGameMode, DefaultOpLevel, GameProfile, OpList, PlayerOpLevel,
};
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_game_mode::{PlayerGameMode, PreviousGameMode};
use mcrs_minecraft_item::inventory::slots;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_save::{SaveLock, WeatherData, write_weather};

use crate::local_world::{client, local_client, world_folder};
use crate::stacks::stack_at;

fn stopped(app: &mut App) -> Option<Result<(), LocalServerError>> {
    app.world_mut()
        .resource_mut::<Messages<LocalServerStopped>>()
        .drain()
        .last()
        .map(|LocalServerStopped(result)| result)
}

static SERVER_TICKS: AtomicU64 = AtomicU64::new(0);

fn count_server_ticks(server: &mut App) {
    offline_server(server);
    server.add_systems(FixedLast, || {
        SERVER_TICKS.fetch_add(1, Ordering::SeqCst);
    });
}

fn weather(app: &mut App) -> Option<WeatherLevel> {
    let world = app.world_mut();
    world.query::<&WeatherLevel>().iter(world).next().copied()
}

fn resources_and_entities(app: &mut App) -> (BTreeSet<String>, usize) {
    let world = app.world_mut();
    let resources = world
        .iter_resources()
        .map(|(_, info, _)| info.name().to_string())
        .collect();
    let entities = world
        .query_filtered::<(), Without<IsResource>>()
        .iter(world)
        .count();
    (resources, entities)
}

#[test]
fn leaving_a_local_world_restores_the_title_world() {
    let folder = world_folder("leave");
    let mut app = client();
    app.update();
    let title = resources_and_entities(&mut app);

    open(&mut app, &folder);
    update_until(&mut app, joined);
    app.world_mut().write_message(LeaveRequest);
    let mut result = None;
    update_until(&mut app, |app| {
        result = stopped(app);
        result.is_some()
    });
    assert_eq!(result, Some(Ok(())));
    app.update();
    assert_eq!(
        resources_and_entities(&mut app),
        title,
        "a session leaves nothing behind"
    );

    open(&mut app, &folder);
    update_until(&mut app, joined);
    let players = app
        .world_mut()
        .query_filtered::<(), With<LocalPlayer>>()
        .iter(app.world())
        .count();
    assert_eq!(players, 1);

    app.world_mut().write_message(AppExit::Success);
    app.update();
    let lock = SaveLock::take(&folder).expect("the server released the world");
    drop(lock);
    std::fs::remove_dir_all(&folder).ok();
}

const HOST: Uuid = Uuid::from_u128(0x5eed);
static HOST_JOINED: AtomicBool = AtomicBool::new(false);
static HOST_LEVEL: AtomicU8 = AtomicU8::new(0);

fn record_host_grant(server: &mut App) {
    online_server_without_services(server);
    server.add_systems(
        FixedLast,
        |profiles: Query<&GameProfile>, ops: Option<Res<OpList>>| {
            let Some(ops) = ops else {
                return;
            };
            for profile in profiles.iter().filter(|profile| profile.id == HOST) {
                HOST_JOINED.store(true, Ordering::SeqCst);
                let level = ops.level_of(&profile.id, DefaultOpLevel::default());
                HOST_LEVEL.store(level.clamped(), Ordering::SeqCst);
            }
        },
    );
}

#[test]
fn the_local_player_logs_in_as_the_host_with_the_owner_op_level() {
    let folder = world_folder("host");
    let mut app = local_client(record_host_grant, |_| {});
    app.world_mut().write_message(OpenLocalWorld {
        folder: folder.clone(),
        host: Some(HOST),
        origin: LocalWorldOrigin::Opened,
        lock: None,
    });
    update_until(&mut app, joined);
    update_until(&mut app, |_| HOST_JOINED.load(Ordering::SeqCst));
    assert_eq!(HOST_LEVEL.load(Ordering::SeqCst), PlayerOpLevel::MAX);
    app.world_mut().write_message(AppExit::Success);
    app.update();
    let lock = SaveLock::take(&folder).expect("the server released the world");
    drop(lock);
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_new_local_player_joins_with_the_server_default_mode_the_first_slot_and_an_empty_hotbar() {
    let folder = world_folder("selection");
    let mut app = local_client(count_server_ticks, |_| {});
    open(&mut app, &folder);
    update_until(&mut app, joined);
    let settled = SERVER_TICKS.load(Ordering::SeqCst) + 20;
    update_until(&mut app, |_| SERVER_TICKS.load(Ordering::SeqCst) >= settled);
    let player = app
        .world_mut()
        .query_filtered::<Entity, With<LocalPlayer>>()
        .single(app.world())
        .expect("one local player");
    assert_eq!(app.world().get::<Selected>(player), Some(&Selected(0)));
    assert_eq!(
        app.world().get::<PlayerGameMode>(player),
        Some(&PlayerGameMode(DefaultGameMode::default().0))
    );
    assert_eq!(
        app.world().get::<PreviousGameMode>(player),
        Some(&PreviousGameMode(None))
    );
    for index in slots::HOTBAR {
        assert_eq!(stack_at(app.world(), player, index), None, "slot {index}");
    }
    app.world_mut().write_message(AppExit::Success);
    app.update();
    let lock = SaveLock::take(&folder).expect("the server released the world");
    drop(lock);
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_held_world_folder_starts_no_server() {
    let folder = world_folder("held");
    let lock = SaveLock::take(&folder).expect("the test takes the lock");
    let mut app = client();
    open(&mut app, &folder);
    let mut result = None;
    update_until(&mut app, |app| {
        result = stopped(app);
        result.is_some()
    });
    assert_eq!(result, Some(Err(LocalServerError::Held)));
    app.update();
    assert!(app.world().get_resource::<LocalServer>().is_none());
    assert!(
        !std::fs::exists(folder.join("level.dat")).unwrap(),
        "no server wrote the folder"
    );
    drop(lock);
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn an_open_waits_for_the_running_server_and_a_further_open_is_refused() {
    let folders = ["wait-first", "wait-second", "wait-third"].map(world_folder);
    let locks = folders
        .each_ref()
        .map(|folder| SaveLock::take(folder).expect("the test takes the lock"));
    let mut app = client();
    let [first, second, third] = &folders;
    open(&mut app, first);
    app.update();
    open(&mut app, second);
    open(&mut app, third);
    let mut results = Vec::new();
    update_until(&mut app, |app| {
        results.extend(
            app.world_mut()
                .resource_mut::<Messages<LocalServerStopped>>()
                .drain()
                .map(|LocalServerStopped(result)| result),
        );
        results.len() >= 3 && app.world().get_resource::<LocalServer>().is_none()
    });
    results.sort_by_key(|result| format!("{result:?}"));
    assert_eq!(
        results,
        [
            Err(LocalServerError::Busy),
            Err(LocalServerError::Held),
            Err(LocalServerError::Held),
        ]
    );
    drop(locks);
    for folder in &folders {
        std::fs::remove_dir_all(folder).ok();
    }
}

#[test]
fn reopening_a_rainy_local_world_syncs_weather_from_server_packets() {
    let folder = world_folder("rainy");
    std::fs::create_dir_all(&folder).unwrap();
    write_weather(
        &folder,
        &WeatherData {
            clear_weather_time: 0,
            rain_time: 6000,
            thunder_time: 6000,
            raining: true,
            thundering: true,
        },
    )
    .unwrap();
    let mut app = client();
    open(&mut app, &folder);
    update_until(&mut app, joined);
    let full = WeatherLevel {
        rain: 1.0,
        thunder: 1.0,
    };
    update_until(&mut app, |app| weather(app) == Some(full));
    assert_eq!(weather(&mut app), Some(full));
    app.world_mut().write_message(AppExit::Success);
    app.update();
    let lock = SaveLock::take(&folder).expect("the server released the world");
    drop(lock);
    std::fs::remove_dir_all(&folder).ok();
}
