use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use bevy::input::InputPlugin;
use bevy::prelude::*;
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use mcrs_minecraft_client_connection::LeaveRequest;
use mcrs_minecraft_client_local_server::test_support::{offline_server, update_until};
use mcrs_minecraft_client_local_world::LocalServerStopped;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_client_world::GuiTick;
use mcrs_minecraft_client_world_time::LocalWorldPause;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_tick::PauseWish;
use mcrs_minecraft_gui_screen::{GuiScreenPlugin, ScreenEntry, WorldPause};

use crate::local_world::LocalWorld;

const FRAME: Duration = Duration::from_millis(30);
const TICK: Duration = Duration::from_millis(50);
const SERVER_TICKS: u32 = 10;

static GAME_TIME: AtomicI64 = AtomicI64::new(0);
static SERVER_TICK_COUNT: Mutex<u32> = Mutex::new(0);
static SERVER_TICKED: Condvar = Condvar::new();

#[derive(Clone, Copy, Debug, PartialEq)]
struct ClientSide {
    client_game_time: Option<GameTime>,
    gui_tick: u64,
    overstep: Duration,
}

#[derive(Clone, Copy, Debug)]
struct Sides {
    game_time: i64,
    client: ClientSide,
}

impl Sides {
    fn read(app: &App) -> Self {
        Self {
            game_time: GAME_TIME.load(Ordering::SeqCst),
            client: ClientSide {
                client_game_time: app.world().get_resource::<GameTime>().copied(),
                gui_tick: app.world().resource::<GuiTick>().0,
                overstep: app.world().resource::<Time<Fixed>>().overstep(),
            },
        }
    }
}

fn watch_server(server: &mut App) {
    offline_server(server);
    server.add_systems(FixedLast, (mirror_game_time, count_server_tick));
}

fn mirror_game_time(time: Option<Res<GameTime>>) {
    if let Some(time) = time {
        GAME_TIME.store(time.0, Ordering::SeqCst);
    }
}

fn count_server_tick() {
    *SERVER_TICK_COUNT.lock().unwrap() += 1;
    SERVER_TICKED.notify_all();
}

fn add_screens(app: &mut App) {
    app.add_plugins((TimePlugin, InputPlugin, GuiScreenPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
        .insert_resource(Time::<Fixed>::from_duration(TICK));
}

fn wait_for_server_tick(tick: u32) {
    let count = SERVER_TICK_COUNT.lock().unwrap();
    drop(
        SERVER_TICKED
            .wait_while(count, |count| *count < tick)
            .unwrap(),
    );
}

fn pass_server_ticks(app: &mut App) {
    let start = *SERVER_TICK_COUNT.lock().unwrap();
    for tick in 1..=SERVER_TICKS {
        wait_for_server_tick(start + tick);
        app.update();
    }
}

fn assert_both_tick(app: &mut App, phase: &str) {
    let before = Sides::read(app);
    pass_server_ticks(app);
    let after = Sides::read(app);
    assert!(
        after.game_time - before.game_time >= i64::from(SERVER_TICKS / 2),
        "{phase}: the server runs game ticks, from {before:?} to {after:?}"
    );
    let most = (FRAME * SERVER_TICKS).as_millis() / TICK.as_millis() + 1;
    let ticks = after.client.gui_tick - before.client.gui_tick;
    assert!(
        ticks > 0 && u128::from(ticks) <= most,
        "{phase}: the client runs {ticks} world ticks in {SERVER_TICKS} frames, at most {most}"
    );
}

#[test]
fn a_screen_that_pauses_stops_the_world_ticks_of_the_local_world_until_it_closes() {
    let mut world = LocalWorld::join("world-pause", watch_server, add_screens);
    let app = &mut world.app;
    assert_both_tick(app, "no screen");

    let running = app.world_mut().spawn(ScreenEntry::default()).id();
    app.update();
    assert_both_tick(app, "a screen that does not pause");

    let pausing = app
        .world_mut()
        .spawn((ScreenEntry::default(), WorldPause::Pause))
        .id();
    app.update();
    let start = Sides::read(app);
    pass_server_ticks(app);
    let paused = Sides::read(app);
    assert!(
        paused.game_time - start.game_time <= 1,
        "the server runs at most one game tick after the frame of the screen, from {start:?} to {paused:?}"
    );
    assert_eq!(
        paused.client, start.client,
        "the client runs no world tick and keeps its partial tick and game time"
    );

    let connection = app
        .world_mut()
        .query_filtered::<Entity, With<JoinedGame>>()
        .single(app.world())
        .unwrap();
    let joined = app
        .world_mut()
        .entity_mut(connection)
        .take::<JoinedGame>()
        .unwrap();
    app.world_mut().despawn(pausing);
    app.update();
    assert_both_tick(app, "the screen that pauses closed after the join ended");
    app.world_mut().entity_mut(connection).insert(joined);

    app.world_mut().despawn(running);
    app.world_mut()
        .spawn((ScreenEntry::default(), WorldPause::Pause));
    app.update();
    pass_server_ticks(app);
    let paused = Sides::read(app);
    app.world_mut().write_message(LeaveRequest);
    update_until(app, |app| {
        let stopped = !app
            .world()
            .resource::<Messages<LocalServerStopped>>()
            .is_empty();
        assert!(
            stopped || app.world().resource::<LocalWorldPause>().0 == PauseWish::Pause,
            "the pause that the server received stays while the host leaves"
        );
        stopped
    });
    let left = Sides::read(app);
    assert_eq!(
        left.game_time, paused.game_time,
        "the server runs no game tick after the host leaves in a pause"
    );
    for _ in 0..4 {
        app.update();
    }
    assert!(
        Sides::read(app).client.gui_tick > left.client.gui_tick,
        "the client ticks again after the host leaves in a pause"
    );
    world.leave();
}
