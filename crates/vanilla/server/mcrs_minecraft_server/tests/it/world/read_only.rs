use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bevy_app::{App, AppExit};
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_math::DVec3;
use mcrs_engine_link::Placement;
use mcrs_minecraft_engine_bridge::{HostAnchorRef, SessionBundle};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_server::WorldFolder;
use mcrs_minecraft_engine_session::{Owner, PlayerSession, PlayerSessionCounter};
use mcrs_minecraft_engine_shared::{DefaultGameMode, GameProfile, SavedSpawn};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_network::OutboundReceiver;
use mcrs_minecraft_protocol::configuration::ClientboundFinishConfiguration;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{ConnectionState, Packet};
use mcrs_minecraft_save::{PlayerDat, write_player_dat};
use mcrs_voxel::BlockPos;

use crate::host_app::{self, label_of, world as dimension_world};
use crate::mock_connection::{bring_client_to, make_mock_raw_connection, received_frames};
use crate::world::persistence::{block_at, landed, save, scratch_world, started};
use crate::world::world_server::{
    OVERWORLD, WorldServer, block_state, dimension_of, place, tick_until, wait_for_generation,
};

const EDITED: BlockPos = BlockPos::new(8, 64, 8);
const IN_FILE: DVec3 = DVec3::new(2000.5, 90.0, 2000.5);
const FAR: DVec3 = DVec3::new(-2000.5, 100.0, -2000.5);
const NEAR_SPAWN: f64 = 32.0;

type Folder = BTreeMap<PathBuf, (Option<Vec<u8>>, SystemTime)>;

fn folder(root: &Path) -> Folder {
    let mut entries = Folder::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        let bytes = if path.is_dir() {
            pending.extend(
                std::fs::read_dir(&path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
            None
        } else {
            Some(std::fs::read(&path).unwrap())
        };
        entries.insert(path, (bytes, modified));
    }
    entries
}

struct Joined {
    connection: Entity,
    session: PlayerSession,
    _outgoing: OutboundReceiver,
}

fn player(app: &mut App, label: Entity, session: PlayerSession) -> Option<Entity> {
    let world = dimension_world(app, label);
    world
        .query_filtered::<(Entity, &Owner), With<Player>>()
        .iter(world)
        .find(|(_, owner)| owner.0 == session)
        .map(|(player, _)| player)
}

fn join(app: &mut App, label: Entity, profile: &GameProfile) -> Joined {
    let host = app.world_mut();
    let session = host.resource_mut::<PlayerSessionCounter>().next();
    let anchor = host
        .spawn((profile.clone(), SessionBundle::new(session)))
        .id();
    let (mut raw, mut outgoing) = make_mock_raw_connection();
    bring_client_to(ConnectionState::Configuration, &mut raw, &mut outgoing);
    let connection = host
        .spawn((
            profile.clone(),
            HostAnchorRef(anchor),
            ServerSideConnection { raw: Box::new(raw) },
        ))
        .id();
    host_app::start_preparation(app, connection);
    tick_host_until(app, "the configuration finished", |_| {
        received_frames(&mut outgoing)
            .iter()
            .any(|frame| frame.id == ClientboundFinishConfiguration::ID)
    });
    host_app::acknowledge_configuration(app, connection);
    tick_until_player(app, label, session, true);
    Joined {
        connection,
        session,
        _outgoing: outgoing,
    }
}

fn tick_host_until(app: &mut App, what: &str, mut done: impl FnMut(&mut App) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !done(app) {
        assert!(
            std::time::Instant::now() < deadline,
            "{what} never happened"
        );
        host_app::tick(app);
    }
}

fn tick_until_player(app: &mut App, label: Entity, session: PlayerSession, present: bool) {
    let what = if present {
        "the player entered"
    } else {
        "the player left"
    };
    tick_host_until(app, what, |app| {
        player(app, label, session).is_some() == present
    });
}

#[derive(Debug, PartialEq)]
struct Arrival {
    near_spawn: bool,
    mode: GameMode,
}

fn arrival(app: &mut App, label: Entity, session: PlayerSession) -> Arrival {
    let [x, _, z] = app.world().resource::<SavedSpawn>().0.pos.map(f64::from);
    let player = player(app, label, session).expect("the player is in the world");
    let world = dimension_world(app, label);
    let at = world.get::<Transform>(player).unwrap().translation;
    Arrival {
        near_spawn: (at.x - x).abs() < NEAR_SPAWN && (at.z - z).abs() < NEAR_SPAWN,
        mode: world.get::<PlayerGameMode>(player).unwrap().0,
    }
}

fn fresh(app: &App) -> Arrival {
    Arrival {
        near_spawn: true,
        mode: app.world().resource::<DefaultGameMode>().0,
    }
}

fn move_to(app: &mut App, label: Entity, session: PlayerSession, position: DVec3) {
    let player = player(app, label, session).expect("the player is in the world");
    let world = dimension_world(app, label);
    world.get_mut::<Transform>(player).unwrap().translation = position;
}

#[test]
fn a_read_only_world_keeps_its_changes_in_memory_and_its_folder_stays_as_it_was() {
    let dir = scratch_world("read-only");
    let (mut source, label) = started(WorldFolder::Save(dir.clone()));
    let glowstone = block_state(&source, "minecraft:glowstone");
    let air = block_state(&source, "minecraft:air");
    place(&mut source, label, PlayerSession(1), EDITED, glowstone);
    tick_until(&mut source, label, "the edit landed", |world| {
        let dimension = dimension_of(world);
        block_at(world, dimension, EDITED) == Some(glowstone)
    });
    save(&mut source, AppExit::Success);
    drop(source);

    let profile = GameProfile {
        id: Uuid::new_v4(),
        username: "Reader".into(),
        properties: Vec::new(),
    };
    let mut dat = PlayerDat::default();
    dat.root.put(
        "Pos",
        NbtTag::List(IN_FILE.to_array().map(NbtTag::Double).to_vec()),
    );
    dat.root.put_int("playerGameType", GameMode::Spectator.id());
    write_player_dat(&dir, profile.id, &dat).unwrap();
    let before = folder(&dir);

    let mut app = WorldServer {
        worlds: Placement::Thread,
        world: Some(WorldFolder::ReadOnly(dir.clone())),
        ..WorldServer::default()
    }
    .start();
    let label = label_of(&app, OVERWORLD);
    wait_for_generation(&mut app, label);

    let first = join(&mut app, label, &profile);
    assert_ne!(fresh(&app).mode, GameMode::Spectator);
    assert_eq!(arrival(&mut app, label, first.session), fresh(&app));
    let home = DVec3::new(8.5, 100.0, 8.5);
    move_to(&mut app, label, first.session, home);
    landed(&mut app, label, EDITED);
    let saved = |app: &mut App| {
        let world = dimension_world(app, label);
        let dimension = dimension_of(world);
        block_at(world, dimension, EDITED)
    };
    assert_eq!(saved(&mut app), Some(glowstone));

    place(&mut app, label, first.session, EDITED, air);
    tick_until(&mut app, label, "the block broke", |world| {
        let dimension = dimension_of(world);
        block_at(world, dimension, EDITED) == Some(air)
    });
    move_to(&mut app, label, first.session, FAR);
    tick_until(&mut app, label, "the edited column unloaded", |world| {
        let dimension = dimension_of(world);
        block_at(world, dimension, EDITED).is_none()
    });
    move_to(&mut app, label, first.session, home);
    landed(&mut app, label, EDITED);
    assert_eq!(saved(&mut app), Some(air), "the broken block came back");

    move_to(&mut app, label, first.session, FAR);
    let changed = player(&mut app, label, first.session).unwrap();
    dimension_world(&mut app, label)
        .get_mut::<PlayerGameMode>(changed)
        .unwrap()
        .0 = GameMode::Spectator;
    app.world_mut().despawn(first.connection);
    tick_until_player(&mut app, label, first.session, false);

    let second = join(&mut app, label, &profile);
    assert_eq!(arrival(&mut app, label, second.session), fresh(&app));
    save(&mut app, AppExit::Success);
    drop(app);
    assert_eq!(folder(&dir), before);

    let (mut again, label) = started(WorldFolder::ReadOnly(dir.clone()));
    let world = dimension_world(&mut again, label);
    let dimension = dimension_of(world);
    assert_eq!(block_at(world, dimension, EDITED), Some(glowstone));
    drop(again);
    let _ = std::fs::remove_dir_all(dir);
}
