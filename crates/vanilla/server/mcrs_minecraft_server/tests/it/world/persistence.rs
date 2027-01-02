use crate::support::found;
use mcrs_engine_store::ChunkVersion;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::support::{test_item_table, test_registries};
use bevy_app::{App, AppExit, Plugin, Update};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use bevy_ecs::world::World;
use bevy_ecs::world::WorldId;
use bevy_math::DVec3;
use mcrs_engine_store::{BatchRecord, DiskStore};
use mcrs_minecraft_anvil::{StoredColumn, StructureStart};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_entity::{JigsawFront, SavedBlockEntity, TypedBlockEntity};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_dimension_job_fixtures::JobPoint;
use mcrs_minecraft_engine_bridge::{HostAnchorRef, SessionBundle};
use mcrs_minecraft_engine_channel::{ShutdownRequest, ToDim};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, WorldSave, WorldSource};
use mcrs_minecraft_engine_dimensions::DimensionAction;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_login::configuration::ConfigurationStatePlugin;
use mcrs_minecraft_engine_player_flow::UnreadablePlayerDat;
use mcrs_minecraft_engine_section::{BlockEntity, SectionIndex, SectionStage};
use mcrs_minecraft_engine_server::WorldFolder;
use mcrs_minecraft_engine_session::{PlayerSession, PlayerSessionCounter, SessionAnchors};
use mcrs_minecraft_engine_shared::{
    CaptureCause, GameProfile, InboundPlayerDespawn, OutboundPlayerLeft, OutboundPlayerReleased,
    PersistScope, PersistedAppExt, PersistedError, PersistedRegistrationError, PersistedRegistry,
    PersistedSnapshot,
};
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_engine_world::WorldPlacement;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_nbt::{Compound, Tag, TagRef};
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_region_disk::{RegionDisk, region_dir};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_save::{
    PlayerDat, WorldGenSettings, write_player_dat, write_world_gen_settings,
};
use mcrs_minecraft_structure_piece::piece::{GridTag, MonumentBuildingTag, SavedPiece};
use mcrs_minecraft_vanilla_chat::ChatPlugin;
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_structure::hardcoded::ocean_monument;
use mcrs_minecraft_worldgen_structure::piece::OceanMonumentPiece;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};
use serde::{Deserialize, Serialize};

use crate::dimension::dimension_list;
use crate::host_app::{self, PlayServer, label_of};
use crate::mock_connection;
use crate::support::write_block;
use crate::support::{preset, row, rows_hold, slot_stack, stack};
use crate::world::player_file::a_vanilla_player_file_writes_back_equal;
use crate::world::world_server::{
    BlockRules, OVERWORLD, WorldServer, admit_viewer, block_state, dimension_of, in_dimension,
    place, place_block_entity, tick_host_until, tick_until, wait_for_generation,
};

const EDITED: BlockPos = BlockPos::new(8, 64, 8);
const CHEST: BlockPos = BlockPos::new(9, 64, 8);
const MONUMENT: BlockPos = BlockPos::new(24, 64, 8);
const SEED: i64 = 4;
const PATIENCE: Duration = Duration::from_secs(120);

pub(crate) fn scratch_world(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mcrs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_world_gen_settings(
        &dir,
        &WorldGenSettings {
            seed: SEED,
            dimensions: preset("minecraft:beta"),
            bonus_chest: false,
            generate_structures: true,
            legacy_custom_options: None,
        },
        test_registries(),
    )
    .unwrap();
    dir
}

pub(crate) fn block_at(
    world: &mut World,
    dimension: Entity,
    pos: BlockPos,
) -> Option<BlockStateId> {
    let index = world.get::<SectionIndex>(dimension)?;
    let section = index.get(SectionPos::from(pos))?;
    if world.get::<SectionStage>(section) != Some(&SectionStage::Loaded) {
        return None;
    }
    let blocks = index.blocks(SectionPos::from(pos))?;
    Some(blocks.get_local(pos.into()))
}

fn viewed(app: &mut App, label: Entity) -> PlayerSession {
    wait_for_generation(app, label);
    admit_viewer(app, label, DVec3::new(8.5, 100.0, 8.5), 2)
}

pub(crate) fn block_in(app: &mut App, label: Entity, pos: BlockPos) -> Option<BlockStateId> {
    in_dimension(app, label, JobPoint::TickEnd, move |world| {
        let dimension = dimension_of(world);
        block_at(world, dimension, pos)
    })
}

pub(crate) fn landed(app: &mut App, label: Entity, pos: BlockPos) {
    tick_until(app, label, "the edited column landed", move |world| {
        let dimension = dimension_of(world);
        block_at(world, dimension, pos).is_some()
    });
}

pub(crate) fn started(folder: WorldFolder) -> (App, Entity, PlayerSession) {
    started_with(BlockRules::Inert, folder)
}

fn started_with(blocks: BlockRules, folder: WorldFolder) -> (App, Entity, PlayerSession) {
    let mut app = WorldServer {
        blocks,
        worlds: WorldPlacement::Pool,
        world: Some(folder),
        ..WorldServer::default()
    }
    .start();
    let label = label_of(&app, OVERWORLD);
    let viewer = viewed(&mut app, label);
    landed(&mut app, label, EDITED);
    (app, label, viewer)
}

pub(crate) fn save(app: &mut App, expected: AppExit) {
    app.world_mut().write_message(ShutdownRequest);
    let deadline = Instant::now() + PATIENCE;
    while app.should_exit().is_none() {
        assert!(Instant::now() < deadline, "the shutdown never exited");
        host_app::tick(app);
    }
    assert_eq!(app.should_exit(), Some(expected), "the shutdown exit");
}

fn spawn_chest(app: &mut App, label: Entity) {
    in_dimension(app, label, JobPoint::TickStart, |world| {
        place_block_entity(world, chest());
    });
}

fn chest() -> TypedBlockEntity {
    TypedBlockEntity::chest(CHEST, "minecraft:chests/simple_dungeon".to_owned(), 7)
}

fn chest_is_there(world: &mut World) -> bool {
    let chest = chest();
    world.query::<&BlockEntity>().iter(world).any(|entity| {
        TypedBlockEntity::from_compound(entity.0.saved())
            .ok()
            .as_ref()
            == Some(&chest)
    })
}

#[test]
fn a_restart_brings_the_world_back_and_a_failed_player_write_fails_the_shutdown() {
    let save_dir = scratch_world("restart");
    let column = ColumnPos::new(MONUMENT.x >> 4, MONUMENT.z >> 4);
    let generated = ocean_monument::rebuild(SEED, column).expect("a monument builds at the column");

    let (mut first, label, session) = started(WorldFolder::Save(save_dir.clone()));
    landed(&mut first, label, MONUMENT);
    let glowstone = block_state(&first, "minecraft:glowstone");
    let chest = block_state(&first, "minecraft:chest");
    place(&mut first, label, session, EDITED, glowstone);
    place(&mut first, label, session, CHEST, chest);
    tick_until(&mut first, label, "the edits landed", move |world| {
        let dimension = dimension_of(world);
        block_at(world, dimension, EDITED) == Some(glowstone)
            && block_at(world, dimension, CHEST) == Some(chest)
    });
    spawn_chest(&mut first, label);
    save(&mut first, AppExit::Success);
    let disk = overworld_disk(&first, &save_dir);
    drop(first);

    let region = save_dir.join("dimensions/minecraft/overworld/region");
    let region = std::fs::read_dir(&region)
        .expect("the overworld holds a region folder")
        .filter_map(Result::ok)
        .find(|entry| entry.path().extension().is_some_and(|ext| ext == "mca"));
    assert!(region.is_some(), "the overworld holds no region file");
    save_monument_without_rooms(disk, column, &generated);

    let (mut second, label, _) = started(WorldFolder::Save(save_dir.clone()));
    landed(&mut second, label, MONUMENT);
    assert_eq!(
        block_in(&mut second, label, EDITED),
        Some(glowstone),
        "the edited block came back as something else"
    );
    assert_eq!(
        block_in(&mut second, label, CHEST),
        Some(chest),
        "the chest block came back as something else"
    );
    tick_until(&mut second, label, "the chest came back", chest_is_there);

    let mut failed = Vec::new();
    row(&mut failed, "a vanilla player file", || {
        let save_dir = save_dir.clone();
        in_dimension(&mut second, label, JobPoint::TickStart, move |world| {
            a_vanilla_player_file_writes_back_equal(world, &save_dir);
        });
    });

    in_dimension(&mut second, label, JobPoint::TickStart, name_the_player);
    let exit = if block_player_files(&save_dir) {
        AppExit::error()
    } else {
        AppExit::Success
    };
    save(&mut second, exit);
    unblock_player_files(&save_dir);

    let disk = overworld_disk(&second, &save_dir);
    drop(second);
    monument_was_saved_with_its_rooms(disk, column, &generated);
    let _ = std::fs::remove_dir_all(save_dir);
    rows_hold(failed);
}

#[test]
fn a_player_write_that_failed_before_the_shutdown_fails_the_exit() {
    let save_dir = scratch_world("failed-player-file");
    let (mut app, label, _) = started(WorldFolder::Save(save_dir.clone()));
    in_dimension(&mut app, label, JobPoint::TickStart, name_the_player);

    let exit = if block_player_files(&save_dir) {
        AppExit::error()
    } else {
        AppExit::Success
    };
    host_app::order_dimension(&mut app, OVERWORLD, DimensionAction::Save);
    tick_host_until(
        &mut app,
        "the save of the dimension",
        host_app::orders_are_answered,
    );
    unblock_player_files(&save_dir);

    save(&mut app, exit);
    drop(app);
    std::fs::remove_dir_all(save_dir).unwrap();
}

fn name_the_player(world: &mut World) {
    let player = world
        .query_filtered::<Entity, With<Player>>()
        .single(world)
        .unwrap();
    world.entity_mut(player).insert(GameProfile {
        id: Uuid::new_v4(),
        username: "walker".into(),
        properties: ProfileProperties::default(),
    });
}

#[cfg(unix)]
fn set_player_files_mode(save_dir: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;

    let players = save_dir.join("players/data");
    std::fs::create_dir_all(&players).unwrap();
    std::fs::set_permissions(&players, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
fn block_player_files(save_dir: &Path) -> bool {
    set_player_files_mode(save_dir, 0o555);
    let probe = save_dir.join("players/data/probe");
    let writable = std::fs::write(&probe, b"").is_ok();
    if writable {
        let _ = std::fs::remove_file(probe);
    }
    !writable
}

#[cfg(unix)]
fn unblock_player_files(save_dir: &Path) {
    set_player_files_mode(save_dir, 0o755);
}

#[cfg(not(unix))]
fn block_player_files(_: &Path) -> bool {
    false
}

#[cfg(not(unix))]
fn unblock_player_files(_: &Path) {}

#[derive(Clone, Copy, Debug)]
enum Reopen {
    NextFrame,
    SameFrame,
}

#[test]
fn a_dimension_closed_at_run_time_keeps_its_edits_when_it_opens_again() {
    let save_dir = scratch_world("reopen");
    let (mut app, mut label, mut viewer) = started(WorldFolder::Save(save_dir.clone()));
    let glowstone = block_state(&app, "minecraft:glowstone");

    for (reopen, pos) in [(Reopen::NextFrame, EDITED), (Reopen::SameFrame, CHEST)] {
        place(&mut app, label, viewer, pos, glowstone);
        tick_until(&mut app, label, "the edit landed", move |world| {
            let dimension = dimension_of(world);
            block_at(world, dimension, pos) == Some(glowstone)
        });

        let closed = label;
        app.world_mut().despawn(closed);
        if let Reopen::NextFrame = reopen {
            host_app::tick(&mut app);
        }
        host_app::order_dimension(&mut app, OVERWORLD, DimensionAction::Open);
        tick_host_until(
            &mut app,
            "the answer of the opening",
            host_app::orders_are_answered,
        );
        label = label_of(&app, OVERWORLD);
        assert_ne!(
            label, closed,
            "the dimension opened again under a new label, {reopen:?}"
        );

        viewer = viewed(&mut app, label);
        landed(&mut app, label, pos);
        assert_eq!(
            block_in(&mut app, label, pos),
            Some(glowstone),
            "the edit was lost when the dimension closed, {reopen:?}"
        );
    }

    drop(app);
    let _ = std::fs::remove_dir_all(save_dir);
}

fn travel_to_the_end(world: &mut World, player: Entity) {
    let transform = *world.get::<Transform>(player).unwrap();
    host_app::travel(world, player, "minecraft:the_end", transform);
}

fn autosaved(world: &World, player: Entity) -> PersistedSnapshot {
    world
        .resource::<PersistedRegistry>()
        .capture_file(world, player, CaptureCause::Autosave)
        .unwrap()
}

#[test]
fn an_inventory_crosses_a_dimension_change() {
    let mut app = host_app::make_host_app();
    app.add_plugins(InventoryPersistencePlugin)
        .add_plugins(ChatPlugin);
    app.insert_resource(test_item_table());
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        &[],
        0,
    );
    let (anchor, _) = server.join(Uuid::new_v4(), "Walker");
    let end = label_of(&server.app, "minecraft:the_end");

    let items = vec![
        slot_stack(0, "minecraft:diamond_sword", 1),
        slot_stack(20, "minecraft:cobblestone", 32),
    ];
    let mut given = PersistedSnapshot::new();
    given.insert("Inventory", Tag::from(items.clone()));
    let occupied = server.on_player(anchor, move |world, player| {
        let registry = world.remove_resource::<PersistedRegistry>().unwrap();
        registry.apply(world, player, &given).unwrap();
        world.insert_resource(registry);
        let occupied = world.get::<Slots>(player).unwrap().occupied().count();
        travel_to_the_end(world, player);
        occupied
    });
    let (_, saved) =
        server.ticks_to_player_in(end, anchor, 3, |world, arrived| autosaved(world, arrived));
    assert_eq!(occupied.take(), Some(2));
    assert_eq!(
        saved.into_compound().get("Inventory"),
        Some(Tag::from(items).view())
    );
}

static CAPTURED: Mutex<Vec<(WorldId, CaptureCause)>> = Mutex::new(Vec::new());

fn captured_in(world: WorldId) -> Vec<CaptureCause> {
    let captured = CAPTURED.lock().unwrap();
    let in_world = captured.iter().filter(|(id, _)| *id == world);
    in_world.map(|(_, cause)| *cause).collect()
}

struct CauseRecorderPlugin;

impl Plugin for CauseRecorderPlugin {
    fn build(&self, app: &mut App) {
        app.register_persisted_codec(
            &["test:cause"],
            PersistScope::Persisted,
            record_cause,
            |_, _, _| Ok(()),
        )
        .unwrap();
    }
}

fn record_cause(
    world: &World,
    _: Entity,
    cause: CaptureCause,
) -> Result<Option<Tag>, PersistedError> {
    CAPTURED.lock().unwrap().push((world.id(), cause));
    Ok(None)
}

#[test]
fn a_dimension_change_and_a_leave_capture_the_player_with_their_cause() {
    let mut app = host_app::make_host_app();
    app.add_plugins(CauseRecorderPlugin);
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        &[],
        0,
    );
    let (anchor, _) = server.join(Uuid::new_v4(), "Walker");
    let end = label_of(&server.app, "minecraft:the_end");

    let overworld = server.on_player(anchor, |world, player| {
        travel_to_the_end(world, player);
        world.id()
    });
    let (_, end_world) = server.ticks_to_player_in(end, anchor, 3, |world, _| world.id());

    let save_dir = std::env::temp_dir().join(format!("mcrs-capture-cause-{}", std::process::id()));
    std::fs::create_dir_all(&save_dir).unwrap();
    let save = WorldSave(save_dir.clone());
    drop(server.at_tick_start_in(end, move |world| world.insert_resource(save)));
    let session = server.session_of(anchor).unwrap();
    server.submit_to(end, ToDim::Despawn(InboundPlayerDespawn { session }));
    server.ticks_all(2);

    let overworld = overworld.take().expect("the player left the overworld");
    assert_eq!(captured_in(overworld), vec![CaptureCause::DimensionChange]);
    assert_eq!(captured_in(end_world), vec![CaptureCause::Leave]);
    drop(server);
    let _ = std::fs::remove_dir_all(save_dir);
}

#[test]
fn a_leave_without_a_world_save_captures_nothing_and_still_ends_the_player() {
    let mut app = host_app::make_host_app();
    app.add_plugins(CauseRecorderPlugin);
    let mut server = PlayServer::start_in(
        app,
        &[("minecraft:overworld", "minecraft:overworld")],
        &[],
        0,
    );
    let (anchor, _) = server.join(Uuid::new_v4(), "Leaver");
    let session = server.session_of(anchor).unwrap();
    let (_, (left, released)) = server.ticks_to_player(anchor, 1, move |world, player| {
        assert!(world.get_resource::<WorldSave>().is_none());
        world.write_message(InboundPlayerDespawn { session });
        world.run_schedule(Update);

        assert_eq!(captured_in(world.id()), []);
        assert!(world.get_entity(player).is_err());
        let left: Vec<PlayerSession> = world
            .resource_mut::<Messages<OutboundPlayerLeft>>()
            .drain()
            .map(|left| left.session)
            .collect();
        let released: Vec<PlayerSession> = world
            .resource_mut::<Messages<OutboundPlayerReleased>>()
            .drain()
            .map(|released| released.session)
            .collect();
        (left, released)
    });
    assert_eq!((left, released), (vec![session], vec![session]));
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Score(i32);

const SCORE_KEYS: &[&str] = &["test:score"];

#[test]
fn a_component_registered_on_the_host_comes_from_the_player_file_and_crosses_dimensions() {
    let save_dir = dimension_list::scratch_world("host-codec");
    let profile = GameProfile {
        id: Uuid::new_v4(),
        username: "Scorer".into(),
        properties: ProfileProperties::default(),
    };
    let mut dat = PlayerDat::default();
    dat.root.insert(SCORE_KEYS[0], 42);
    write_player_dat(&save_dir, profile.id, &dat).unwrap();

    let mut app = host_app::make_host_app();
    app.register_persisted::<Score>(SCORE_KEYS, PersistScope::Persisted)
        .unwrap();
    app.insert_resource(WorldSource(save_dir.clone()))
        .insert_resource(WorldSave(save_dir.clone()))
        .init_resource::<SessionAnchors>()
        .add_plugins(ConfigurationStatePlugin);
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        &[],
        0,
    );
    let end = label_of(&server.app, "minecraft:the_end");
    let host = server.app.world_mut();
    let session = host.resource_mut::<PlayerSessionCounter>().next(|_| false);
    let anchor = host
        .spawn((profile.clone(), SessionBundle::new(session)))
        .id();
    let (raw, _outgoing) = mock_connection::make_mock_raw_connection();
    let connection = host
        .spawn((
            profile,
            HostAnchorRef(anchor),
            ServerSideConnection { raw: Box::new(raw) },
        ))
        .id();
    host_app::start_preparation(&mut server.app, connection);
    server.ticks_all(4);
    host_app::acknowledge_configuration(&mut server.app, connection);
    server.ticks_all(4);

    let read = server.on_player(anchor, |world, player| {
        let score = world.get::<Score>(player).copied();
        travel_to_the_end(world, player);
        score
    });
    let (_, (score, unreadable, saved)) =
        server.ticks_to_player_in(end, anchor, 3, |world, arrived| {
            (
                world.get::<Score>(arrived).copied(),
                world.get::<UnreadablePlayerDat>(arrived).is_some(),
                autosaved(world, arrived),
            )
        });
    assert_eq!(read.take(), Some(Some(Score(42))));
    assert_eq!(score, Some(Score(42)));
    assert!(!unreadable);
    assert_eq!(
        saved.into_compound().get(SCORE_KEYS[0]),
        Some(TagRef::Int(42))
    );
    drop(server);
    let _ = std::fs::remove_dir_all(save_dir);
}

fn file_keys(world: &World) -> Vec<&'static str> {
    world.resource::<PersistedRegistry>().file_keys().collect()
}

#[derive(Clone)]
struct DimensionCodecPlugin;

impl Plugin for DimensionCodecPlugin {
    fn build(&self, app: &mut App) {
        for keys in [SCORE_KEYS, &["test:dimension_only"]] {
            assert_eq!(
                app.register_persisted::<Score>(keys, PersistScope::TravelOnly),
                Err(PersistedRegistrationError::Closed(keys))
            );
        }
    }
}

#[test]
fn only_the_host_registers_codecs_and_only_before_the_first_dimension() {
    let mut app = host_app::make_host_app();
    app.register_persisted::<Score>(SCORE_KEYS, PersistScope::Persisted)
        .unwrap();
    app.add_dimension_plugin(DimensionCodecPlugin);
    let in_dimension = host_app::look_when_built(&mut app, |world| file_keys(world));
    let mut server = PlayServer::start(app, &[], 0);

    let late: &[&str] = &["test:late"];
    assert_eq!(
        server
            .app
            .register_persisted::<Score>(late, PersistScope::Persisted),
        Err(PersistedRegistrationError::Closed(late))
    );

    let in_dimension = in_dimension.try_recv().expect("the dimension is built");
    let on_host = file_keys(server.app.world());
    assert_eq!(on_host, in_dimension);
    assert!(on_host.contains(&SCORE_KEYS[0]));
}

fn overworld_disk(app: &App, save_dir: &std::path::Path) -> RegionDisk {
    let key = OVERWORLD.parse().unwrap();
    RegionDisk::new(
        region_dir(save_dir, &key).unwrap(),
        ColumnLayout::new(-4, 24).expect("a column extent"),
        app.world().resource::<Blocks>().clone(),
        (**app.world().resource::<CurrentRegistries>()).clone(),
    )
}

const KEPT_Y: i32 = 100;

struct KeptCase {
    name: &'static str,
    position: Option<BlockPos>,
    blocks: Vec<(BlockPos, BlockStateId)>,
    writes: Vec<(BlockPos, BlockStateId)>,
    becomes: Vec<(BlockPos, BlockStateId)>,
    saved: Vec<SavedBlockEntity>,
    left: Vec<SavedBlockEntity>,
}

struct Copper {
    left: BlockStateId,
    right: BlockStateId,
    exposed_left: BlockStateId,
    exposed_right: BlockStateId,
    statue: BlockStateId,
    exposed_statue: BlockStateId,
}

fn copper_states(blocks: &Blocks) -> Copper {
    let state = |name: &str, properties: &[(&str, &str)]| {
        let block = blocks.block(name).expect("the block is declared");
        properties
            .iter()
            .fold(block.default_state_id, |state, (property, value)| {
                block
                    .with_text(state, property, value)
                    .expect("the block takes the value")
            })
    };
    let half = |name, side| state(name, &[("type", side), ("facing", "north")]);
    Copper {
        left: half("minecraft:copper_chest", "left"),
        right: half("minecraft:copper_chest", "right"),
        exposed_left: half("minecraft:exposed_copper_chest", "left"),
        exposed_right: half("minecraft:exposed_copper_chest", "right"),
        statue: state("minecraft:copper_golem_statue", &[]),
        exposed_statue: state("minecraft:exposed_copper_golem_statue", &[]),
    }
}

fn at(x: i32) -> BlockPos {
    BlockPos::new(x, KEPT_Y, 3)
}

fn chest_entry(pos: Option<BlockPos>) -> Compound {
    let mut compound = Compound::new();
    compound.insert("id", "minecraft:chest".to_owned());
    if let Some(pos) = pos {
        compound.insert("x", pos.x);
        compound.insert("y", pos.y);
        compound.insert("z", pos.z);
    }
    let mut held = stack("minecraft:bread", 3);
    held.insert("Slot", 4_i8);
    compound.insert("Items", vec![Tag::Compound(held)]);
    compound
}

fn kept(pos: Option<BlockPos>) -> SavedBlockEntity {
    let mut compound = chest_entry(pos);
    compound.insert("id", "test:unknown".to_owned());
    SavedBlockEntity::Kept(compound)
}

fn valid(pos: Option<BlockPos>) -> SavedBlockEntity {
    let at = pos.expect("a valid entry has a position");
    let front = JigsawFront::default();
    SavedBlockEntity::read_placed(chest_entry(pos), BlockEntityType::Chest, at, front).entity
}

fn copper_cases(stone: BlockStateId, copper: &Copper) -> [KeptCase; 3] {
    let pair = |x| vec![(at(x), copper.left), (at(x + 1), copper.right)];
    let entries = |x| vec![valid(Some(at(x))), kept(Some(at(x)))];
    [
        KeptCase {
            name: "the other half of a copper chest changes its stage",
            position: Some(at(8)),
            blocks: pair(8),
            writes: vec![(at(9), copper.exposed_right)],
            becomes: vec![(at(8), copper.exposed_left), (at(9), copper.exposed_right)],
            saved: entries(8),
            left: entries(8),
        },
        KeptCase {
            name: "another block replaces a copper chest half",
            position: Some(at(11)),
            blocks: pair(11),
            writes: vec![(at(11), stone)],
            becomes: vec![(at(11), stone)],
            saved: entries(11),
            left: vec![],
        },
        KeptCase {
            name: "a copper golem statue changes its stage",
            position: Some(at(14)),
            blocks: vec![(at(14), copper.statue)],
            writes: vec![(at(14), copper.exposed_statue)],
            becomes: vec![(at(14), copper.exposed_statue)],
            saved: vec![kept(Some(at(14)))],
            left: vec![kept(Some(at(14)))],
        },
    ]
}

fn kept_entry_cases(
    stone: BlockStateId,
    chest: BlockStateId,
    turned: BlockStateId,
    copper: &Copper,
) -> Vec<KeptCase> {
    let case = |name, position: Option<BlockPos>, writes: Vec<_>, saved: Vec<_>, left| {
        let stored = position.map(|pos| (pos, chest));
        KeptCase {
            name,
            position,
            blocks: stored.into_iter().collect(),
            writes: (position.into_iter())
                .flat_map(|pos| writes.iter().map(move |&state| (pos, state)))
                .collect(),
            becomes: Vec::new(),
            saved,
            left,
        }
    };
    let [
        replaced,
        turned_at,
        untouched,
        back,
        beside_turned,
        beside_replaced,
    ] = [1, 2, 3, 4, 5, 6].map(|x| Some(at(x)));
    let outside = Some(BlockPos::new(7, 1000, 3));
    let mut cases = vec![
        case(
            "another block replaces the block",
            replaced,
            vec![stone],
            vec![kept(replaced)],
            vec![],
        ),
        case(
            "the block turns",
            turned_at,
            vec![turned],
            vec![kept(turned_at)],
            vec![kept(turned_at)],
        ),
        case(
            "a block of the section changes elsewhere",
            untouched,
            vec![],
            vec![kept(untouched)],
            vec![kept(untouched)],
        ),
        case(
            "another block and then the first one come in one tick",
            back,
            vec![stone, chest],
            vec![kept(back)],
            vec![],
        ),
        case(
            "the block of a valid entry and a kept one turns",
            beside_turned,
            vec![turned],
            vec![valid(beside_turned), kept(beside_turned)],
            vec![valid(beside_turned), kept(beside_turned)],
        ),
        case(
            "another block replaces the block of a valid entry and a kept one",
            beside_replaced,
            vec![stone],
            vec![valid(beside_replaced), kept(beside_replaced)],
            vec![],
        ),
        case(
            "the position is outside the dimension",
            outside,
            vec![],
            vec![kept(outside)],
            vec![kept(outside)],
        ),
        case(
            "the entry has no position",
            None,
            vec![],
            vec![kept(None)],
            vec![kept(None)],
        ),
    ];
    cases.extend(copper_cases(stone, copper));
    cases
}

#[test]
fn a_kept_entry_leaves_the_save_only_when_another_block_replaces_its_block() {
    let save_dir = scratch_world("kept-entries");
    let column = ColumnPos::new(0, 0);
    let (mut first, _, _) = started(WorldFolder::Save(save_dir.clone()));
    save(&mut first, AppExit::Success);
    let mut disk = overworld_disk(&first, &save_dir);
    let blocks = first.world().resource::<Blocks>().clone();
    let stone = block_state(&first, "minecraft:stone");
    let chest = block_state(&first, "minecraft:chest");
    let turned = blocks
        .block("minecraft:chest")
        .and_then(|block| block.with_text(chest, "facing", "south"))
        .expect("a chest turns");
    drop(first);

    let cases = kept_entry_cases(stone, chest, turned, &copper_states(&blocks));

    let mut stored = found(disk.read_column(column).unwrap())
        .expect("the column is saved")
        .chunk;
    let section =
        usize::try_from(SectionPos::from(BlockPos::new(0, KEPT_Y, 0)).y - stored.min_section_y)
            .expect("the section is in the column");
    for case in &cases {
        for &(pos, state) in case.blocks.iter().filter(|(pos, _)| pos.y == KEPT_Y) {
            let local = LocalPos::from(pos);
            stored.sections[section]
                .blocks
                .make_mut()
                .set_local(local, state);
        }
        stored.block_entities.extend(case.saved.iter().cloned());
    }
    write_column(&mut disk, column, &stored);

    let folder = WorldFolder::Save(save_dir.clone());
    let (mut second, label, _) = started_with(BlockRules::Vanilla, folder);
    landed(&mut second, label, BlockPos::new(0, KEPT_Y, 0));
    let writes: Vec<_> = cases.iter().flat_map(|case| case.writes.clone()).collect();
    in_dimension(&mut second, label, JobPoint::TickStart, move |world| {
        for (pos, state) in writes {
            write_block(world, pos, state, BlockUpdateFlags::ALL);
        }
    });
    save(&mut second, AppExit::Success);

    let written = found(
        overworld_disk(&second, &save_dir)
            .read_column(column)
            .unwrap(),
    )
    .expect("the column is saved")
    .chunk;
    let mut failed = Vec::new();
    for case in &cases {
        row(&mut failed, case.name, || {
            for &(pos, state) in &case.becomes {
                let held = written.sections[section]
                    .blocks
                    .get_local(LocalPos::from(pos));
                assert_eq!(held, state, "{pos:?}");
            }
            let held: Vec<_> = written
                .block_entities
                .iter()
                .filter(|entry| entry.position() == case.position)
                .cloned()
                .collect();
            assert_eq!(held, case.left);
        });
    }
    rows_hold(failed);
    let _ = std::fs::remove_dir_all(&save_dir);
}

fn write_column(disk: &mut RegionDisk, column: ColumnPos, stored: &StoredColumn) {
    let payload = disk.encoder().encode(column, stored).unwrap();
    disk.write_batch([BatchRecord {
        key: column,
        version: ChunkVersion::default(),
        encoded: &payload,
    }])
    .unwrap();
}

fn save_monument_without_rooms(
    mut disk: RegionDisk,
    column: ColumnPos,
    generated: &OceanMonumentPiece,
) {
    let mut stored = found(disk.read_column(column).unwrap()).expect("the column is saved");
    stored.chunk.structures.starts.insert(
        ResourceLocationBuf::minecraft("monument").unwrap(),
        StructureStart {
            references: 0,
            pieces: vec![SavedPiece::OceanMonumentBuilding(MonumentBuildingTag {
                header: GridTag {
                    bounds: [
                        generated.bounds.min.x,
                        generated.bounds.min.y,
                        generated.bounds.min.z,
                        generated.bounds.max.x,
                        generated.bounds.max.y,
                        generated.bounds.max.z,
                    ],
                    orientation: generated.orientation.data_2d(),
                    gen_depth: 0,
                },
                rooms: vec![],
                children: vec![],
            })],
        },
    );
    write_column(&mut disk, column, &stored.chunk);
}

fn monument_was_saved_with_its_rooms(
    mut disk: RegionDisk,
    column: ColumnPos,
    generated: &OceanMonumentPiece,
) {
    let stored = found(disk.read_column(column).unwrap()).expect("the column is saved");
    let start =
        &stored.chunk.structures.starts[&ResourceLocationBuf::minecraft("monument").unwrap()];
    let saved = match &start.pieces[..] {
        [SavedPiece::OceanMonumentBuilding(tag)] => tag,
        other => panic!("the start holds {other:?}"),
    };
    assert_eq!(saved.rooms.len(), generated.rooms.len());
    assert_eq!(saved.children.len(), generated.children.len());
    assert!(!saved.rooms.is_empty() && !saved.children.is_empty());
    for (saved, generated) in saved.rooms.iter().zip(&generated.rooms) {
        assert_eq!(saved.index, generated.index);
        assert_eq!(saved.openings, generated.has_opening.map(i8::from));
    }
}
