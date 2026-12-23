use std::collections::BTreeMap;

use bevy_app::App;
use bevy_ecs::change_detection::Tick;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, Vec2};
use bevy_state::prelude::NextState;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_bridge::{DimInputs, HostAnchorRef};
use mcrs_minecraft_engine_cells::{DimCells, DimSubAppHandle, TickDimensions, TickDimensionsSet};
use mcrs_minecraft_engine_channel::{JoinPose, JoinPrepared, RoutedInput, ToDim};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_dimension::{DimSpawnQueue, DimSpawnRequest};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_login::LoginState;
use mcrs_minecraft_engine_login::login::LoginPlugin;
use mcrs_minecraft_engine_player_flow::PersistedSnapshotExt;
use mcrs_minecraft_engine_server::{drain_dim_spawn_queue, take_dim_outputs};
use mcrs_minecraft_engine_session::{
    Place, PlayerSession, PlayerSessionCounter, Session, SessionPlacement,
};
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerSpawn, PersistedSnapshot};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_resource::ResourceKeyBuf;

use mcrs_minecraft_engine_login::configuration::ConfigurationStatePlugin;

use crate::mock_connection;
use crate::support::{self, row, rows_hold};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use std::sync::Arc;

fn build_host_app() -> App {
    let mut app = crate::host_app::make_host_app();
    app.insert_resource(support::dimension_list_with_extra());

    app.init_resource::<PlayerSessionCounter>();
    app.init_resource::<mcrs_minecraft_engine_session::SessionAnchors>();
    app.add_message::<InboundPlayerSpawn>();
    app.init_resource::<RoutedControl>();
    app.add_systems(
        TickDimensions,
        keep_routed_control
            .after(TickDimensionsSet::Route)
            .before(TickDimensionsSet::Tick),
    );

    app.add_plugins(LoginPlugin::offline());
    app.add_plugins(ConfigurationStatePlugin);

    app
}

fn spawn_accepted_connection(app: &mut App) -> (Entity, Entity) {
    let profile = GameProfile {
        id: Uuid::new_v4(),
        username: "test_player".into(),
        properties: vec![],
    };
    let (raw, _) = mock_connection::make_mock_raw_connection();
    let connection_entity = app
        .world_mut()
        .spawn(ServerSideConnection { raw: Box::new(raw) })
        .id();
    app.world_mut()
        .entity_mut(connection_entity)
        .insert((profile, LoginState::Accepted));
    app.update();

    let host_anchor = app
        .world()
        .entity(connection_entity)
        .get::<HostAnchorRef>()
        .copied()
        .expect("HostAnchorRef present after login")
        .0;
    (connection_entity, host_anchor)
}

fn enter_prepared_world(app: &mut App, connection: Entity, host_anchor: Entity) {
    crate::host_app::start_preparation(app, connection);
    app.update();
    let session = crate::host_app::session_of(app, host_anchor).expect("session present");
    let dim = app
        .world()
        .get::<SessionPlacement>(host_anchor)
        .and_then(|placement| placement.place().dim())
        .expect("a dimension prepares the join");
    app.world_mut().write_message(JoinPrepared {
        dim,
        session,
        pose: JoinPose::At(Transform::IDENTITY),
    });
    app.update();
    crate::host_app::acknowledge_configuration(app, connection);
}

fn live_dimension(app: &mut App, key: ResourceKeyBuf<Dimension>) -> Entity {
    let label = app.world_mut().spawn((DimSubAppHandle, key)).id();
    app.world_mut().resource_mut::<DimInputs>().insert(label);
    label
}

#[derive(Resource, Default)]
struct RoutedControl(BTreeMap<Entity, Vec<InboundPlayerSpawn>>);

fn keep_routed_control(mut routed: MessageReader<RoutedInput>, mut kept: ResMut<RoutedControl>) {
    for input in routed.read() {
        kept.0
            .entry(input.dim)
            .or_default()
            .extend(input.control.iter().filter_map(cloned_spawn));
    }
}

fn cloned_spawn(message: &ToDim) -> Option<InboundPlayerSpawn> {
    match message {
        ToDim::Spawn(spawn) => Some(spawn.clone()),
        _ => None,
    }
}

fn take_control(app: &mut App, label: Entity) -> Vec<InboundPlayerSpawn> {
    let mut control = app
        .world_mut()
        .resource_mut::<RoutedControl>()
        .0
        .remove(&label)
        .unwrap_or_default();
    let mut inputs = app.world_mut().resource_mut::<DimInputs>();
    control.extend(inputs.control(label).iter().filter_map(cloned_spawn));
    inputs.remove(label);
    inputs.insert(label);
    control
}

fn send_spawn(app: &mut App, label: Entity, spawn: InboundPlayerSpawn) {
    let sent = app
        .world_mut()
        .resource_mut::<DimInputs>()
        .send_control(label, ToDim::Spawn(spawn));
    assert!(sent, "the dimension takes input");
}

fn game_transition_emits_initial_spawn(app: &mut App, dim_label: Entity) {
    let (connection_entity, host_anchor) = spawn_accepted_connection(app);

    enter_prepared_world(app, connection_entity, host_anchor);

    let spawns = take_control(app, dim_label);
    assert_eq!(
        spawns.len(),
        1,
        "exactly one ToDim::Spawn should be sent to the dim"
    );
    assert_eq!(
        Some(spawns[0].session),
        app.world()
            .get::<Session>(host_anchor)
            .map(|carried| carried.0),
        "the spawn names the session of the host anchor"
    );

    let world = app.world();
    assert_eq!(
        world
            .get::<SessionPlacement>(host_anchor)
            .expect("session present")
            .place(),
        Place::Joining(dim_label),
        "the session must be joining the selected dim label"
    );
}

fn join_with_live_nether_end_and_overworld(
    saved: Option<ResourceKeyBuf<Dimension>>,
    expected: ResourceKeyBuf<Dimension>,
) {
    use mcrs_minecraft_engine_dimension::WorldSave;
    use mcrs_minecraft_save::{PlayerDat, write_player_dat};

    let mut app = build_host_app();
    let save = std::env::temp_dir().join(format!("mcrs-join-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&save).unwrap();
    app.insert_resource(WorldSave(save.clone()));

    let (connection_entity, host_anchor) = spawn_accepted_connection(&mut app);
    let uuid = app
        .world()
        .get::<GameProfile>(connection_entity)
        .expect("profile")
        .id;
    if let Some(dimension) = &saved {
        write_player_dat(&save, uuid, &{
            let mut dat = PlayerDat::default();
            dat.root.put_string("Dimension", dimension.to_string());
            dat
        })
        .unwrap();
    }

    let live: Vec<_> = [
        mcrs_minecraft_dimension_key::dimension_keys::THE_NETHER,
        mcrs_minecraft_dimension_key::dimension_keys::THE_END,
        mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD,
    ]
    .into_iter()
    .map(|name| {
        let key = ResourceKeyBuf::<Dimension>::from(name);
        let label = live_dimension(&mut app, key.clone());
        (key, label)
    })
    .collect();

    enter_prepared_world(&mut app, connection_entity, host_anchor);

    let joined = live
        .iter()
        .find(|(key, ..)| *key == expected)
        .expect("the expected dimension is live")
        .1;
    assert_eq!(
        app.world()
            .get::<SessionPlacement>(host_anchor)
            .expect("session present")
            .place(),
        Place::Joining(joined),
        "{saved:?}"
    );
    for (key, label) in &live {
        let spawns = usize::from(*key == expected);
        assert_eq!(
            take_control(&mut app, *label).len(),
            spawns,
            "{saved:?} into {key:?}"
        );
    }
    std::fs::remove_dir_all(&save).unwrap();
}

#[test]
fn a_joining_player_enters_its_saved_dimension_or_else_the_overworld() {
    let nether =
        ResourceKeyBuf::<Dimension>::from(mcrs_minecraft_dimension_key::dimension_keys::THE_NETHER);
    let overworld =
        ResourceKeyBuf::<Dimension>::from(mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD);
    let gone = "test:gone".parse().unwrap();
    for (saved, expected) in [
        (Some(nether.clone()), nether),
        (Some(gone), overworld.clone()),
        (None, overworld),
    ] {
        join_with_live_nether_end_and_overworld(saved, expected);
    }
}

fn no_live_dim_no_spawn() {
    let mut app = build_host_app();

    let (connection_entity, host_anchor) = spawn_accepted_connection(&mut app);

    crate::host_app::start_preparation(&mut app, connection_entity);
    app.update();

    let world = app.world();

    assert_eq!(
        world
            .get::<SessionPlacement>(host_anchor)
            .expect("session present")
            .place(),
        Place::Unplaced,
        "the session must stay unplaced when no dim is live"
    );
}

fn no_duplicate_spawn_on_reread() {
    use mcrs_minecraft_engine_entity::Player;

    let mut app = build_host_app();

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Playing);
    app.update();
    app.world_mut()
        .resource_mut::<DimSpawnQueue>()
        .0
        .push(DimSpawnRequest {
            dimension: mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD.into(),
            dimension_type: crate::support::dimension_type(
                mcrs_minecraft_dimension_key::dimension_type_keys::OVERWORLD,
            ),
        });
    drain_dim_spawn_queue(&mut app);

    let dim_label = {
        let mut q = app.world_mut().query::<(Entity, &DimSubAppHandle)>();
        q.iter(app.world())
            .map(|(e, _)| e)
            .next()
            .expect("one DimSubAppHandle")
    };

    send_spawn(
        &mut app,
        dim_label,
        InboundPlayerSpawn {
            session: PlayerSession(1),
            snapshot: PersistedSnapshot::joining_player(
                Uuid::new_v4(),
                "cursor_test".into(),
                DVec3::new(0.0, 64.0, 0.0),
                Vec2::ZERO,
                Some(crate::support::client_info_with_view_distance(12)),
            ),
            dimensions: Vec::new().into(),
        },
    );

    app.update();
    app.update();
    app.update();

    let player_count = {
        let world = crate::host_app::world(&mut app, dim_label);
        world
            .query_filtered::<Entity, With<Player>>()
            .iter(world)
            .count()
    };
    assert_eq!(
        player_count, 1,
        "cursor semantics: only one Player entity despite multiple pumps after a single spawn"
    );
}

fn joining_players_share_the_baked_dimension_list(
    app: &mut App,
    dim_label: Entity,
    baked: &Arc<[ResourceKeyBuf<Dimension>]>,
) {
    for _ in 0..2 {
        let (connection, host_anchor) = spawn_accepted_connection(app);
        enter_prepared_world(app, connection, host_anchor);
    }

    let lists: Vec<_> = take_control(app, dim_label)
        .into_iter()
        .map(|spawn| spawn.dimensions)
        .collect();
    assert_eq!(lists.len(), 2);
    for sent in &lists {
        assert!(Arc::ptr_eq(sent, baked));
    }
}

#[test]
fn entering_the_game_spawns_the_player_once_and_shares_the_baked_dimension_list() {
    let mut failed = Vec::new();
    row(
        &mut failed,
        "no live dimension sends no spawn",
        no_live_dim_no_spawn,
    );
    row(
        &mut failed,
        "a re-read does not spawn a second player",
        no_duplicate_spawn_on_reread,
    );

    let mut app = build_host_app();
    let list = support::dimension_list_with_extra();
    let baked = Arc::clone(list.keys());
    app.insert_resource(list);
    let dim_label = live_dimension(
        &mut app,
        mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD.into(),
    );
    row(&mut failed, "the transition sends one spawn", || {
        game_transition_emits_initial_spawn(&mut app, dim_label);
    });
    row(
        &mut failed,
        "joining players share the baked dimension list",
        || joining_players_share_the_baked_dimension_list(&mut app, dim_label, &baked),
    );
    rows_hold(failed);
}

fn every_registry_resource_of_the_host_reaches_every_dimension(app: &mut App) {
    use mcrs_minecraft_block::definition::Blocks;
    use mcrs_minecraft_core::Versioned;
    use mcrs_minecraft_engine_registries::RegistrySnapshot;
    use mcrs_minecraft_item::Items;
    use mcrs_minecraft_registries::CurrentRegistries;
    use std::any::type_name;

    let expected = [
        type_name::<CurrentRegistries>(),
        type_name::<Blocks>(),
        type_name::<Items>(),
    ];

    let resource_names = |world: &World| -> Vec<String> {
        world
            .iter_resources()
            .map(|(_, info, _)| info.name().to_string())
            .collect()
    };
    let candidates: Vec<String> = resource_names(app.world())
        .into_iter()
        .filter(|name| is_registry_type(name))
        .collect();
    assert!(
        candidates
            .iter()
            .any(|name| name.contains("CurrentRegistries")),
        "the host holds no registry resource to check: {candidates:?}"
    );

    let host_snapshot = Arc::clone(
        app.world()
            .resource::<Versioned<RegistrySnapshot>>()
            .value(),
    );
    let dimensions = crate::host_app::sub_apps(app);
    assert_eq!(dimensions.len(), 2);
    for dimension in dimensions {
        let held = resource_names(dimension.world());
        for name in expected {
            assert!(held.iter().any(|held| held == name), "{name}: {held:?}");
        }
        let missing: Vec<&String> = candidates
            .iter()
            .filter(|candidate| !held.contains(candidate))
            .collect();
        assert!(
            missing.is_empty(),
            "host resources of a registry type that no dimension received: {missing:#?}"
        );
        let snapshot = dimension.world().resource::<Versioned<RegistrySnapshot>>();
        assert!(
            Arc::ptr_eq(&host_snapshot, snapshot.value()),
            "a dimension holds its own snapshot, not the host's"
        );
    }
}

fn is_registry_type(name: &str) -> bool {
    let head = name.split('<').next().unwrap_or(name);
    let leaf = head.rsplit("::").next().unwrap_or(head);
    matches!(
        leaf,
        "Registry" | "Registries" | "CurrentRegistries" | "Blocks" | "Items"
    )
}

#[test]
fn host_registry_resources_reach_every_dimension_in_one_snapshot() {
    let mut app = crate::host_app::make_host_app();
    crate::host_app::drive_to_playing(&mut app);
    crate::host_app::materialise_sub_apps(&mut app, &[OVERWORLD, NETHER]);

    let mut failed = Vec::new();
    row(
        &mut failed,
        "every registry resource of the host reaches every dimension",
        || every_registry_resource_of_the_host_reaches_every_dimension(&mut app),
    );
    row(
        &mut failed,
        "a registry resource is not changed on the second tick",
        || a_registry_resource_is_not_changed_on_the_second_tick(&mut app),
    );
    rows_hold(failed);
}

const OVERWORLD: (&str, &str) = ("minecraft:overworld", "minecraft:overworld");
const NETHER: (&str, &str) = ("minecraft:the_nether", "minecraft:the_nether");

fn dimension_labels(app: &mut App) -> Vec<(Entity, ResourceKeyBuf<Dimension>)> {
    let mut query = app
        .world_mut()
        .query_filtered::<(Entity, &ResourceKeyBuf<Dimension>), With<DimSubAppHandle>>();
    query
        .iter(app.world())
        .map(|(label, key)| (label, key.clone()))
        .collect()
}

fn a_registry_resource_is_not_changed_on_the_second_tick(app: &mut App) {
    let labels = dimension_labels(app);
    assert_eq!(labels.len(), 2);
    let overworld = labels
        .iter()
        .find(|(_, key)| *key == mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD)
        .expect("the overworld is live")
        .0;

    send_spawn(
        app,
        overworld,
        InboundPlayerSpawn {
            session: PlayerSession(1),
            snapshot: PersistedSnapshot::joining_player(
                Uuid::new_v4(),
                "second_tick".into(),
                DVec3::new(0.0, 64.0, 0.0),
                Vec2::ZERO,
                Some(crate::support::client_info_with_view_distance(12)),
            ),
            dimensions: Vec::new().into(),
        },
    );

    app.update();
    {
        use mcrs_minecraft_engine_entity::Player;
        let world = crate::host_app::world(app, overworld);
        assert_eq!(
            world
                .query_filtered::<Entity, With<Player>>()
                .iter(world)
                .count(),
            1
        );
    }
    let since: Vec<_> = labels
        .iter()
        .map(|(label, _)| {
            let world = crate::host_app::world(app, *label);
            (*label, world.increment_change_tick())
        })
        .collect();
    app.update();

    for (label, since) in since {
        let world = crate::host_app::world(app, label);
        assert!(
            !registry_resources_changed_since(world, since),
            "a registry resource changed on a tick without a swap"
        );
    }
}

fn registry_resources_changed_since(world: &World, since: Tick) -> bool {
    use mcrs_minecraft_core::Versioned;
    use mcrs_minecraft_engine_registries::RegistrySnapshot;
    use mcrs_minecraft_registries::CurrentRegistries;

    let now = world.read_change_tick();
    let snapshot = world
        .get_resource_change_ticks::<Versioned<RegistrySnapshot>>()
        .expect("the dimension holds the snapshot");
    let current = world
        .get_resource_change_ticks::<CurrentRegistries>()
        .expect("the dimension holds the registries");
    snapshot.is_changed(since, now) || current.is_changed(since, now)
}

fn separate_load() -> mcrs_minecraft_registries::Registries {
    use mcrs_minecraft_loot_table_bake::add_loot_tables;
    use mcrs_minecraft_registry_fixtures::test_registries_with;

    test_registries_with(add_loot_tables)
}

fn assert_every_dimension_holds_the_hosts_registries(app: &mut App) {
    use mcrs_minecraft_registries::{CurrentRegistries, Registries};

    let host = Registries::clone(app.world().resource::<CurrentRegistries>());
    let dimensions = crate::host_app::sub_apps(app);
    assert!(!dimensions.is_empty(), "the host has no dimensions");
    for dimension in dimensions {
        let held = dimension.world().resource::<CurrentRegistries>();
        assert!(
            Registries::ptr_eq(&host, held),
            "dimension holds registries of another load, not the host's"
        );
    }
}

#[test]
fn every_dimension_holds_the_hosts_registries_arc() {
    let mut app = crate::host_app::make_host_app();
    crate::host_app::drive_to_playing(&mut app);
    crate::host_app::materialise_sub_apps(&mut app, &[OVERWORLD, NETHER]);

    assert_every_dimension_holds_the_hosts_registries(&mut app);
}

#[test]
#[should_panic(expected = "dimension holds registries of another load, not the host's")]
fn a_dimension_holding_another_load_fails_the_pointer_check() {
    use mcrs_minecraft_registries::CurrentRegistries;

    let mut app = crate::host_app::make_host_app();
    crate::host_app::drive_to_playing(&mut app);
    crate::host_app::materialise_sub_apps(&mut app, &[OVERWORLD, NETHER]);

    let other = separate_load();
    crate::host_app::sub_apps(&mut app)
        .into_iter()
        .next()
        .expect("a dimension is live")
        .world_mut()
        .insert_resource(CurrentRegistries::new(other));

    assert_every_dimension_holds_the_hosts_registries(&mut app);
}

fn snapshot_ticks(app: &mut App) -> Vec<(Entity, Tick)> {
    let labels: Vec<Entity> = app.world().resource::<DimCells>().labels().collect();
    labels
        .into_iter()
        .map(|label| {
            (
                label,
                crate::host_app::world(app, label).increment_change_tick(),
            )
        })
        .collect()
}

fn dimensions_that_replaced_their_snapshot(app: &mut App, since: &[(Entity, Tick)]) -> usize {
    use mcrs_minecraft_core::Versioned;
    use mcrs_minecraft_engine_registries::RegistrySnapshot;

    since
        .iter()
        .filter(|(label, since)| {
            let world = crate::host_app::world(app, *label);
            world
                .get_resource_change_ticks::<Versioned<RegistrySnapshot>>()
                .is_some_and(|ticks| ticks.is_changed(*since, world.read_change_tick()))
        })
        .count()
}

#[test]
fn swapped_set_reaches_dimensions_next_tick_idle_tick_replaces_nothing() {
    use mcrs_minecraft_engine_registries::replace_registries;
    use mcrs_minecraft_registries::{CurrentRegistries, Registries};

    let mut app = crate::host_app::make_host_app();
    crate::host_app::drive_to_playing(&mut app);
    crate::host_app::materialise_sub_apps(&mut app, &[OVERWORLD, NETHER]);
    let dimensions = app.world().resource::<DimCells>().len();

    let old = Registries::clone(app.world().resource::<CurrentRegistries>());
    replace_registries(app.world_mut(), separate_load());

    let since = snapshot_ticks(&mut app);
    app.update();

    assert_every_dimension_holds_the_hosts_registries(&mut app);
    for dimension in crate::host_app::sub_apps(&mut app) {
        let held = dimension.world().resource::<CurrentRegistries>();
        assert!(
            !Registries::ptr_eq(&old, held),
            "a dimension still holds the replaced registries"
        );
    }
    assert_eq!(
        dimensions_that_replaced_their_snapshot(&mut app, &since),
        dimensions
    );

    let since = snapshot_ticks(&mut app);
    app.update();
    assert_eq!(dimensions_that_replaced_their_snapshot(&mut app, &since), 0);
}

#[test]
fn a_burst_of_players_enters_the_game_in_one_tick_and_all_spawn() {
    use mcrs_minecraft_engine_dimension::DimDespawnQueue;
    use mcrs_minecraft_engine_entity::Player;

    let mut app = build_host_app();
    crate::host_app::drive_to_playing(&mut app);
    crate::host_app::materialise_sub_apps(
        &mut app,
        &[("minecraft:overworld", "minecraft:overworld")],
    );
    let dim_label = crate::host_app::label_of(&app, "minecraft:overworld");

    let players = 64;
    let connections: Vec<Entity> = (0..players)
        .map(|_| spawn_accepted_connection(&mut app).0)
        .collect();
    for &connection in &connections {
        crate::host_app::start_preparation(&mut app, connection);
    }
    for _ in 0..3 {
        app.update();
        take_dim_outputs(app.world_mut());
    }
    for &connection in &connections {
        crate::host_app::acknowledge_configuration(&mut app, connection);
    }
    for _ in 0..3 {
        app.update();
    }

    assert!(
        app.world().resource::<DimDespawnQueue>().0.is_empty(),
        "a burst of joins is no reason to tear the dimension down"
    );
    let world = crate::host_app::world(&mut app, dim_label);
    let spawned = world
        .query_filtered::<Entity, With<Player>>()
        .iter(world)
        .count();
    assert_eq!(
        spawned, players,
        "every player that entered the game must spawn in the dimension"
    );
}
