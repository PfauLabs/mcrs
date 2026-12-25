use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Added;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Commands, Populated};
use bevy_math::DVec3;
use mcrs_minecraft_core::MaxViewDistance;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_edge::MuxerLink;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_protocol::client_information::ChatMode;
use mcrs_minecraft_protocol::uuid::Uuid;

use crate::host_app::{self, Arrival, PlayServer, label_of, sent_to};
use crate::support::client_information;
use crate::world::world_server::{OVERWORLD, WorldServer, lockstep_tick, wait_for_generation};

const QUIET_TICKS: usize = 30;
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Shift {
    loaded: Vec<(i32, i32)>,
    forgotten: Vec<(i32, i32)>,
    radius: Vec<i32>,
}

fn settle(
    app: &mut App,
    label: Entity,
    session: PlayerSession,
    held: &mut BTreeSet<(i32, i32)>,
) -> Shift {
    let deadline = Instant::now() + PATIENCE;
    let mut shift = Shift::default();
    let mut quiet = 0;
    while shift.loaded.is_empty() && shift.forgotten.is_empty() || quiet < QUIET_TICKS {
        assert!(Instant::now() < deadline, "the view never settled");
        quiet += 1;
        app.world_mut()
            .resource_mut::<MuxerLink>()
            .acknowledge_batch(session, 64.0);
        for packet in sent_to(session, lockstep_tick(app, label)) {
            match packet {
                PacketPayload::ChunkLoad { column, .. } => {
                    held.insert((column.x, column.z));
                    shift.loaded.push((column.x, column.z));
                    quiet = 0;
                }
                PacketPayload::ChunkUnload(forget) => {
                    held.remove(&(forget.x, forget.z));
                    shift.forgotten.push((forget.x, forget.z));
                    quiet = 0;
                }
                PacketPayload::SetChunkCacheRadius(cache) => shift.radius.push(cache.radius.0),
                _ => {}
            }
        }
    }
    shift
}

#[test]
fn a_client_information_in_play_shrinks_and_grows_the_view() {
    let app = WorldServer::default().start();
    let label = label_of(&app, OVERWORLD);
    let mut server = PlayServer { app, dim: label };
    wait_for_generation(&mut server.app, label);
    let arrival = Arrival {
        uuid: Uuid::from_u128(1),
        name: "Viewer",
        position: DVec3::new(8.5, 100.0, 8.5),
        view_distance: 3,
    };
    let anchor = host_app::admit(&mut server.app, label, &arrival);
    let session = server.session_of(anchor).expect("a placed session");
    let mut held = BTreeSet::new();
    settle(&mut server.app, label, session, &mut held);
    let wide = held.clone();

    server.queue(anchor, &client_information(8, ChatMode::Enabled));
    server.queue(anchor, &client_information(2, ChatMode::Enabled));
    let shrunk = settle(&mut server.app, label, session, &mut held);
    assert_eq!(shrunk.loaded, [], "a smaller view sends no column");
    let lost: BTreeSet<(i32, i32)> = shrunk.forgotten.iter().copied().collect();
    assert_eq!(
        lost.len(),
        shrunk.forgotten.len(),
        "each column is forgotten once"
    );
    assert_eq!(
        lost,
        &wide - &held,
        "the client forgets what it held outside the view"
    );
    assert!(
        held.iter().all(|&(x, z)| x.abs() <= 3 && z.abs() <= 3),
        "the client keeps only the view of 2 and its ring: {held:?}"
    );
    let narrow = held.clone();

    server.queue(anchor, &client_information(3, ChatMode::Enabled));
    let grown = settle(&mut server.app, label, session, &mut held);
    assert_eq!(grown.forgotten, [], "a larger view forgets no column");
    assert_eq!(held, wide, "the view of 3 comes back");
    let mut sent = grown.loaded;
    sent.sort_unstable();
    let ring: Vec<(i32, i32)> = (&wide - &narrow).into_iter().collect();
    assert_eq!(sent, ring, "only the columns that entered the view go out");
}

#[derive(Clone)]
struct HoldJoined;

impl Plugin for HoldJoined {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, hold_joined.before(TickSet::ClientInput));
    }
}

fn hold_joined(joined: Populated<Entity, Added<Player>>, mut commands: Commands) {
    for player in &joined {
        commands.entity(player).insert(MaxViewDistance::HELD);
    }
}

#[test]
fn a_held_player_gets_25_columns_and_the_rest_of_its_view_when_the_limit_goes_away() {
    let app = WorldServer::default().start_with(|app| {
        app.add_dimension_plugin(HoldJoined);
    });
    let label = label_of(&app, OVERWORLD);
    let mut server = PlayServer { app, dim: label };
    wait_for_generation(&mut server.app, label);
    let arrival = Arrival {
        uuid: Uuid::from_u128(1),
        name: "Viewer",
        position: DVec3::new(8.5, 100.0, 8.5),
        view_distance: 3,
    };
    let anchor = host_app::admit(&mut server.app, label, &arrival);
    let session = server.session_of(anchor).expect("a placed session");
    let square = |reach: i32| -> BTreeSet<(i32, i32)> {
        (-reach..=reach)
            .flat_map(|x| (-reach..=reach).map(move |z| (x, z)))
            .collect()
    };
    let mut held = BTreeSet::new();
    let first = settle(&mut server.app, label, session, &mut held);
    assert_eq!(first.radius, [1]);
    assert_eq!(first.loaded.len(), 25);
    assert_eq!(held, square(2));

    let player = server.player(anchor);
    server
        .world()
        .entity_mut(player)
        .remove::<MaxViewDistance>();
    let opened = settle(&mut server.app, label, session, &mut held);
    assert_eq!(opened.radius, [3]);
    assert_eq!(opened.forgotten, []);
    let mut sent = opened.loaded;
    sent.sort_unstable();
    let rest: Vec<(i32, i32)> = (&square(4) - &square(2)).into_iter().collect();
    assert_eq!(sent, rest, "no column goes out a second time");
}
