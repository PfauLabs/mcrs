use crate::routed_inputs::routed_control;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use bevy_app::App;
use bevy_ecs::change_detection::Tick;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, Vec2};
use mcrs_minecraft_dimension_job_fixtures::{DimensionJobs, JobPoint};
use mcrs_minecraft_dimension_key::dimension_keys::{
    OVERWORLD as OVERWORLD_KEY, THE_NETHER as NETHER_KEY,
};
use mcrs_minecraft_engine_bridge::{DimInputs, HostAnchorRef};
use mcrs_minecraft_engine_cells::{DimSubAppHandle, TickDimensions, TickDimensionsSet};
use mcrs_minecraft_engine_channel::{JoinPose, JoinPrepared, RoutedInput, ToDim};
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_dimension::{RunningDimension, RunningDimensions};
use mcrs_minecraft_engine_dimensions::{ListedRecipe, RecipeSource, StartList};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_login::login::LoginPlugin;
use mcrs_minecraft_engine_login::{ConfigurationStep, LoginState};
use mcrs_minecraft_engine_server::take_dim_outputs;
use mcrs_minecraft_engine_session::{
    Place, PlayerSession, PlayerSessionCounter, Session, SessionPlacement,
};
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerSpawn};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_player_file_fixtures::test_profile;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::{Names, Registries};
use mcrs_minecraft_resource::{ResourceKeyBuf, rl};
use mcrs_minecraft_save::StartDimensions;
use mcrs_minecraft_world_preset::dimension::{DimensionEntry, StructureGeneration};

use mcrs_minecraft_engine_login::configuration::ConfigurationStatePlugin;

use crate::mock_connection;
use crate::support::{self, row, rows_hold};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_profile::ProfileProperties;

fn build_host_app() -> App {
    let mut app = crate::host_app::make_host_app();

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

    app.insert_resource(LoginMode::Offline);
    app.add_plugins(LoginPlugin::default());
    app.add_plugins(ConfigurationStatePlugin);

    app
}

fn spawn_accepted_connection(app: &mut App) -> (Entity, Entity) {
    let profile = GameProfile {
        id: Uuid::new_v4(),
        username: "test_player".into(),
        properties: ProfileProperties::default(),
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

fn prepare_join(app: &mut App, connection: Entity, host_anchor: Entity) -> Entity {
    crate::host_app::start_preparation(app, connection);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        app.update();
        let placement = app.world().get::<SessionPlacement>(host_anchor);
        if let Some(dim) = placement.and_then(|placement| placement.place().dim()) {
            return dim;
        }
        assert!(Instant::now() < deadline, "no dimension prepares the join");
        std::thread::yield_now();
    }
}

fn enter_prepared_world(app: &mut App, connection: Entity, host_anchor: Entity) {
    let dim = prepare_join(app, connection, host_anchor);
    let session = crate::host_app::session_of(app, host_anchor).expect("session present");
    app.world_mut().write_message(JoinPrepared {
        dim,
        session,
        pose: JoinPose::At(Transform::IDENTITY),
    });
    app.update();
    crate::host_app::acknowledge_configuration(app, connection);
    app.update();
}

fn live_dimension(app: &mut App, key: ResourceKeyBuf<Dimension>) -> Entity {
    let label = app.world_mut().spawn((DimSubAppHandle, key.clone())).id();
    let holds_world_spawn = mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD == key;
    app.world_mut()
        .resource_mut::<RunningDimensions>()
        .insert(RunningDimension {
            label,
            key,
            dimension_type: support::dimension_type("minecraft:overworld"),
            has_weather: false,
            holds_world_spawn,
        });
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
    app.world_mut()
        .resource_mut::<Messages<RoutedInput>>()
        .clear();
    control.extend(
        routed_control(app.world_mut(), label)
            .into_iter()
            .filter_map(cloned_spawn),
    );
    app.world_mut()
        .resource_mut::<Messages<RoutedInput>>()
        .clear();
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
    use mcrs_minecraft_engine_dimension::{WorldSave, WorldSource};
    use mcrs_minecraft_save::{PlayerDat, write_player_dat};

    let mut app = build_host_app();
    let save = std::env::temp_dir().join(format!("mcrs-join-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&save).unwrap();
    app.insert_resource(WorldSource(save.clone()));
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
            dat.root.insert("Dimension", dimension.to_string());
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

#[test]
fn a_file_without_a_dimension_keeps_its_position_when_the_spawn_dimension_is_closed() {
    use mcrs_minecraft_engine_dimension::{WorldSave, WorldSource};
    use mcrs_minecraft_engine_shared::SavedSpawn;
    use mcrs_minecraft_motion_state::Rotation;
    use mcrs_minecraft_nbt::{Compound, Tag};
    use mcrs_minecraft_save::{PlayerDat, RespawnData, write_player_dat};

    #[derive(Resource, Default)]
    struct Poses(Vec<JoinPose>);

    fn keep_poses(mut routed: MessageReader<RoutedInput>, mut poses: ResMut<Poses>) {
        let messages = routed.read().flat_map(|input| &input.control);
        poses.0.extend(messages.filter_map(|message| match message {
            ToDim::Prepare(join) => Some(join.pose),
            _ => None,
        }));
    }

    let mut app = build_host_app();
    let save = std::env::temp_dir().join(format!("mcrs-closed-spawn-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&save).unwrap();
    app.insert_resource(WorldSource(save.clone()));
    app.insert_resource(WorldSave(save.clone()));
    app.init_resource::<Poses>();
    app.add_systems(
        TickDimensions,
        keep_poses
            .after(TickDimensionsSet::Route)
            .before(TickDimensionsSet::Tick),
    );
    app.insert_resource(SavedSpawn(RespawnData {
        dimension: "test:gone".parse().unwrap(),
        ..RespawnData::default()
    }));
    live_dimension(
        &mut app,
        mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD.into(),
    );
    let (connection, host_anchor) = spawn_accepted_connection(&mut app);
    let uuid = app
        .world()
        .get::<GameProfile>(connection)
        .expect("profile")
        .id;
    let at = DVec3::new(10.5, 70.0, -3.5);
    write_player_dat(&save, uuid, &{
        let data_version = PlayerDat::default().data_version;
        let mut dat = PlayerDat::new(data_version, Compound::new());
        dat.root
            .insert("Pos", at.to_array().map(Tag::Double).to_vec());
        dat.root
            .insert("Rotation", [90.0, 10.0].map(Tag::Float).to_vec());
        dat
    })
    .unwrap();

    prepare_join(&mut app, connection, host_anchor);

    assert_eq!(
        app.world().resource::<Poses>().0,
        [JoinPose::At(Transform {
            translation: at,
            rotation: Rotation::new(90.0, 10.0),
        })]
    );
    std::fs::remove_dir_all(&save).unwrap();
}

#[test]
fn the_login_lists_the_open_dimensions_in_order() {
    let mut app = build_host_app();
    let labels = [
        "test:extra",
        "minecraft:the_end",
        "minecraft:overworld",
        "minecraft:the_nether",
    ]
    .map(|name| live_dimension(&mut app, name.parse().unwrap()));
    let (connection, host_anchor) = spawn_accepted_connection(&mut app);

    enter_prepared_world(&mut app, connection, host_anchor);

    let lists: Vec<Vec<String>> = labels
        .into_iter()
        .flat_map(|label| take_control(&mut app, label))
        .map(|spawn| spawn.dimensions.iter().map(ToString::to_string).collect())
        .collect();
    assert_eq!(
        lists,
        [[
            "minecraft:overworld",
            "minecraft:the_nether",
            "minecraft:the_end",
            "test:extra"
        ]]
    );
}

#[test]
fn a_player_whose_saved_dimension_opens_slowly_at_the_start_enters_it() {
    use mcrs_minecraft_engine_dimension::{WorldSave, WorldSource};
    use mcrs_minecraft_save::{PlayerDat, write_player_dat};

    let mut app = build_host_app();
    let save = std::env::temp_dir().join(format!("mcrs-early-join-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&save).unwrap();
    app.insert_resource(WorldSource(save.clone()));
    app.insert_resource(WorldSave(save.clone()));
    let nether =
        ResourceKeyBuf::<Dimension>::from(mcrs_minecraft_dimension_key::dimension_keys::THE_NETHER);
    let listed = [
        mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD,
        mcrs_minecraft_dimension_key::dimension_keys::THE_NETHER,
    ]
    .map(|name| {
        let entry = DimensionEntry {
            dimension_type: support::dimension_type("minecraft:overworld"),
            generator: support::flat_without_layers(),
            structures: StructureGeneration::default(),
        };
        let source = RecipeSource::ServerList;
        (name.into(), ListedRecipe { source, entry })
    });
    app.insert_resource(StartList::new(listed, StartDimensions::new()));
    crate::host_app::drive_to_playing(&mut app);

    let (connection, host_anchor) = spawn_accepted_connection(&mut app);
    let uuid = app
        .world()
        .get::<GameProfile>(connection)
        .expect("profile")
        .id;
    write_player_dat(&save, uuid, &{
        let mut dat = PlayerDat::default();
        dat.root.insert("Dimension", nether.to_string());
        dat
    })
    .unwrap();

    app.world_mut()
        .entity_mut(connection)
        .insert(ConnectionState::Configuration);
    for _ in 0..3 {
        app.update();
    }
    assert!(
        !app.world()
            .entity(connection)
            .contains::<ConfigurationStep>()
    );

    crate::host_app::carry_out_orders_until(&mut app, |app| support::start_list_is_open(app));
    for _ in 0..2 {
        app.update();
    }
    assert!(
        app.world()
            .entity(connection)
            .contains::<ConfigurationStep>()
    );

    enter_prepared_world(&mut app, connection, host_anchor);
    assert_eq!(
        app.world()
            .get::<SessionPlacement>(host_anchor)
            .expect("session present")
            .place(),
        Place::Joining(crate::host_app::label_of(&app, nether.as_str()))
    );
    std::fs::remove_dir_all(&save).unwrap();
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

fn update_and_count_players(app: &mut App, dimension: Entity) -> usize {
    let players = crate::host_app::send_job(app, dimension, JobPoint::TickEnd, |world| {
        let mut players = world.query_filtered::<(), With<Player>>();
        players.iter(world).count()
    });
    app.update();
    players.take().expect("the dimension ran its tick")
}

fn no_duplicate_spawn_on_reread() {
    let mut app = build_host_app();

    DimensionJobs::add_to(&mut app, OVERWORLD_KEY.into());
    crate::host_app::drive_to_playing(&mut app);
    crate::host_app::materialise_sub_apps(
        &mut app,
        &[("minecraft:overworld", "minecraft:overworld")],
    );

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
            profile: test_profile(),
            snapshot: crate::support::joining_snapshot(
                DVec3::new(0.0, 64.0, 0.0),
                Vec2::ZERO,
                Some(crate::support::client_info_with_view_distance(12)),
            ),
            dimensions: Vec::new().into(),
        },
    );

    app.update();
    app.update();
    let player_count = update_and_count_players(&mut app, dim_label);
    assert_eq!(
        player_count, 1,
        "cursor semantics: only one Player entity despite multiple pumps after a single spawn"
    );
}

fn joining_players_get_the_running_dimensions(
    app: &mut App,
    dim_label: Entity,
    running: &[ResourceKeyBuf<Dimension>],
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
        assert_eq!(**sent, *running);
    }
}

#[test]
fn entering_the_game_spawns_the_player_once_and_sends_the_running_dimensions() {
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
    let overworld =
        ResourceKeyBuf::<Dimension>::from(mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD);
    let dim_label = live_dimension(&mut app, overworld.clone());
    row(&mut failed, "the transition sends one spawn", || {
        game_transition_emits_initial_spawn(&mut app, dim_label);
    });
    row(
        &mut failed,
        "joining players get the running dimensions",
        || joining_players_get_the_running_dimensions(&mut app, dim_label, &[overworld]),
    );
    rows_hold(failed);
}

fn every_registry_resource_of_the_host_reaches_every_dimension(app: &mut App) {
    use mcrs_minecraft_block::definition::Blocks;
    use mcrs_minecraft_item::Items;
    use mcrs_minecraft_registries::{CurrentRegistries, Registries};
    use std::any::type_name;

    let expected = [
        type_name::<CurrentRegistries>(),
        type_name::<Blocks>(),
        type_name::<Items>(),
    ];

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

    let host_registries = Registries::clone(app.world().resource::<CurrentRegistries>());
    let dimensions: Vec<_> = dimension_labels(app)
        .into_iter()
        .map(|label| {
            let host_registries = host_registries.clone();
            crate::host_app::send_job(app, label, JobPoint::TickStart, move |world| {
                let held = world.resource::<CurrentRegistries>();
                let shared = std::ptr::eq(block_names(&host_registries), block_names(held));
                (resource_names(world), shared)
            })
        })
        .collect();
    assert_eq!(dimensions.len(), 2);
    app.update();
    for dimension in dimensions {
        let (held, shares_registries) = dimension.take().expect("the dimension ran its first tick");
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
        assert!(
            shares_registries,
            "a dimension holds its own registries, not the host's"
        );
    }
}

fn resource_names(world: &World) -> Vec<String> {
    world
        .iter_resources()
        .map(|(_, info, _)| info.name().to_string())
        .collect()
}

fn block_names(registries: &Registries) -> &Names {
    registries
        .names_of(rl!("minecraft:block"))
        .expect("the block registry is loaded")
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
fn host_registry_resources_reach_every_dimension() {
    let mut app = crate::host_app::make_host_app();
    for key in [OVERWORLD_KEY, NETHER_KEY] {
        DimensionJobs::add_to(&mut app, key.into());
    }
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

fn dimension_labels(app: &mut App) -> Vec<Entity> {
    let mut query = app
        .world_mut()
        .query_filtered::<Entity, With<DimSubAppHandle>>();
    query.iter(app.world()).collect()
}

fn a_registry_resource_is_not_changed_on_the_second_tick(app: &mut App) {
    let labels = dimension_labels(app);
    assert_eq!(labels.len(), 2);
    for (&label, session) in labels.iter().zip(1..) {
        send_spawn(
            app,
            label,
            InboundPlayerSpawn {
                session: PlayerSession(session),
                profile: test_profile(),
                snapshot: crate::support::joining_snapshot(
                    DVec3::new(0.0, 64.0, 0.0),
                    Vec2::ZERO,
                    Some(crate::support::client_info_with_view_distance(12)),
                ),
                dimensions: Vec::new().into(),
            },
        );
    }

    let first: Vec<_> = labels
        .iter()
        .map(|&label| {
            crate::host_app::send_job(app, label, JobPoint::TickEnd, |world| {
                let mut players = world.query_filtered::<(), With<Player>>();
                let players = players.iter(world).count();
                (players, world.increment_change_tick())
            })
        })
        .collect();
    app.update();
    let second: Vec<_> = labels
        .iter()
        .zip(first)
        .map(|(&label, first)| {
            let (players, since) = first.take().expect("the dimension ran its tick");
            assert_eq!(players, 1);
            crate::host_app::send_job(app, label, JobPoint::TickEnd, move |world| {
                registry_resources_changed_since(world, since)
            })
        })
        .collect();
    app.update();

    for changed in second {
        assert_eq!(
            changed.take(),
            Some(false),
            "a registry resource changed on a tick"
        );
    }
}

fn registry_resources_changed_since(world: &World, since: Tick) -> bool {
    use mcrs_minecraft_registries::CurrentRegistries;

    let now = world.read_change_tick();
    let current = world
        .get_resource_change_ticks::<CurrentRegistries>()
        .expect("the dimension holds the registries");
    current.is_changed(since, now)
}

#[test]
fn a_burst_of_players_enters_the_game_in_one_tick_and_all_spawn() {
    let mut app = build_host_app();
    DimensionJobs::add_to(&mut app, OVERWORLD_KEY.into());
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
    for _ in 0..2 {
        app.update();
    }
    let spawned = update_and_count_players(&mut app, dim_label);

    assert!(
        app.world()
            .resource::<RunningDimensions>()
            .iter()
            .any(|running| running.label == dim_label),
        "a burst of joins is no reason to tear the dimension down"
    );
    assert_eq!(
        spawned, players,
        "every player that entered the game must spawn in the dimension"
    );
}
