use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use glam::DVec3;
use mcrs_engine_tile_delta::{EntityEvent, SubjectEvent};
use mcrs_minecraft_dimension_key::dimension_keys::THE_NETHER;
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player::{PlayerRespawned, PlayerTrackerPlugin};
use mcrs_minecraft_engine_player_state::{Arrival, DepartureRequest, DepartureRequests};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{
    GameProfile, Hidden, HiddenEntity, InboundPlayerDespawn, TileEvents, Unlisted,
};
use mcrs_minecraft_engine_tab_list::OutboundTabPlayer;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_value::{PlayerSprinting, ShiftKey};
use mcrs_minecraft_motion_state::{Rotation, Transform};
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_replication::{
    Listing, PlayerData, PlayerProfile, Pose as PublishedPose, ReplicationData,
};

#[derive(Default)]
struct Vanish;

fn test_app() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((TimePlugin, PlayerTrackerPlugin))
        .add_message::<InboundPlayerDespawn>()
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    app.update();
    let dimension = app
        .world_mut()
        .spawn(DimensionTypeConfig::new(-64, 384))
        .id();
    (app, dimension)
}

fn spawn_player(app: &mut App, dimension: Entity, session: u32) -> Entity {
    app.world_mut()
        .spawn((
            Player,
            Owner(PlayerSession(session)),
            GameProfile {
                id: Uuid::from_u128(u128::from(session)),
                username: "Alice".to_owned(),
                properties: ProfileProperties::default(),
            },
            Transform::default(),
            InDimension(dimension),
            Pose::Standing,
            ShiftKey::default(),
            PlayerSprinting::default(),
        ))
        .id()
}

fn run_events(app: &mut App) -> Vec<SubjectEvent<ReplicationData>> {
    app.update();
    let deltas = app.world_mut().resource_mut::<TileEvents>().take();
    deltas
        .tiles
        .iter()
        .flat_map(|delta| delta.events.iter().cloned())
        .collect()
}

type Joined = (
    EntityId,
    Option<PlayerProfile>,
    Vec<SubjectEvent<ReplicationData>>,
);

fn joined(app: &mut App) -> Option<Joined> {
    let mut events = run_events(app).into_iter();
    match events.next()? {
        SubjectEvent {
            subject,
            event: EntityEvent::Spawn(ReplicationData::Player(PlayerData::Spawn(spawn))),
        } => Some((subject, spawn.spawn_profile, events.collect())),
        _ => None,
    }
}

fn listings(app: &mut App) -> Vec<Listing> {
    app.world_mut()
        .resource_mut::<Messages<OutboundTabPlayer>>()
        .drain()
        .map(|change| {
            assert_eq!(change.session, PlayerSession(1));
            change.sight.listing()
        })
        .collect()
}

fn alice() -> Option<PlayerProfile> {
    Some(PlayerProfile {
        username: "Alice".to_owned(),
        properties: ProfileProperties::default(),
    })
}

fn event(subject: EntityId, event: EntityEvent<ReplicationData>) -> SubjectEvent<ReplicationData> {
    SubjectEvent { subject, event }
}

fn data(subject: EntityId, data: PlayerData) -> Vec<SubjectEvent<ReplicationData>> {
    vec![event(subject, EntityEvent::Data(data.into()))]
}

#[test]
fn a_change_of_the_reasons_reports_one_listing_of_that_player() {
    let (mut app, dimension) = test_app();
    let player = spawn_player(&mut app, dimension, 1);
    let (id, profile, rest) = joined(&mut app).unwrap();
    assert_eq!((profile, rest), (None, Vec::new()));
    assert_eq!(listings(&mut app), [Listing::Listed]);

    app.world_mut().entity_mut(player).insert(Unlisted(Vanish));
    assert_eq!(
        run_events(&mut app),
        data(id, PlayerData::SpawnProfile(alice()))
    );
    assert_eq!(listings(&mut app), [Listing::Unlisted]);
    assert_eq!(run_events(&mut app), Vec::new());
    assert_eq!(listings(&mut app), []);

    app.world_mut()
        .entity_mut(player)
        .remove::<Unlisted<Vanish>>();
    assert_eq!(
        run_events(&mut app),
        data(id, PlayerData::SpawnProfile(None))
    );
    assert_eq!(listings(&mut app), [Listing::Listed]);

    app.world_mut()
        .entity_mut(player)
        .insert(HiddenEntity(Vanish));
    assert_eq!(run_events(&mut app), vec![event(id, EntityEvent::Hide)]);
    assert_eq!(listings(&mut app), [], "hiding leaves the list alone");
}

#[test]
fn a_player_that_joins_unlisted_spawns_unlisted() {
    let (mut app, dimension) = test_app();
    let player = spawn_player(&mut app, dimension, 1);
    app.world_mut().entity_mut(player).insert(Hidden(Vanish));
    let (id, profile, rest) = joined(&mut app).unwrap();
    assert_eq!(
        (profile, rest),
        (alice(), vec![event(id, EntityEvent::Hide)])
    );
    assert_eq!(listings(&mut app), [Listing::Unlisted]);
}

#[test]
fn a_hidden_player_publishes_its_exact_pose_before_it_is_shown() {
    let (mut app, dimension) = test_app();
    let player = spawn_player(&mut app, dimension, 1);
    let (id, ..) = joined(&mut app).unwrap();
    app.world_mut()
        .entity_mut(player)
        .insert(HiddenEntity(Vanish));
    assert_eq!(run_events(&mut app), vec![event(id, EntityEvent::Hide)]);

    let moved = Transform::from_translation(DVec3::new(0.3, 0.0, 0.0))
        .with_rotation(Rotation::new(90.0, 10.0));
    *app.world_mut().get_mut::<Transform>(player).unwrap() = moved;
    assert_eq!(run_events(&mut app), Vec::new());

    app.world_mut()
        .entity_mut(player)
        .remove::<HiddenEntity<Vanish>>();
    let pose = PublishedPose {
        position: moved.translation,
        look: moved.rotation.into(),
    };
    let exact = EntityEvent::Move(PlayerData::Pose(pose).into());
    assert_eq!(
        run_events(&mut app),
        vec![event(id, exact), event(id, EntityEvent::Show)]
    );
}

#[test]
fn a_respawn_does_not_show_a_player_that_a_plugin_hid() {
    let (mut app, dimension) = test_app();
    let player = spawn_player(&mut app, dimension, 1);
    let (id, ..) = joined(&mut app).unwrap();
    app.world_mut()
        .entity_mut(player)
        .insert(HiddenEntity(Vanish));
    assert_eq!(run_events(&mut app), vec![event(id, EntityEvent::Hide)]);

    app.world_mut().write_message(PlayerRespawned { player });
    assert_eq!(run_events(&mut app), vec![event(id, EntityEvent::Respawn)]);
    assert_eq!(run_events(&mut app), Vec::new());
}

#[test]
fn a_respawn_reaches_the_viewers_only_when_the_player_stays_in_the_dimension() {
    let (mut app, dimension) = test_app();
    app.init_resource::<DepartureRequests>();
    let player = spawn_player(&mut app, dimension, 1);
    let (id, ..) = joined(&mut app).unwrap();
    let departure = DepartureRequest {
        player,
        to: THE_NETHER.to_buf(),
        arrival: Arrival::respawned(Transform::default()),
    };

    app.world_mut().write_message(PlayerRespawned { player });
    let mut departures = app.world_mut().resource_mut::<DepartureRequests>();
    departures.order(departure);
    assert_eq!(run_events(&mut app), Vec::new());

    let mut departures = app.world_mut().resource_mut::<DepartureRequests>();
    departures.cancel(player);
    assert_eq!(run_events(&mut app), vec![event(id, EntityEvent::Respawn)]);
    assert_eq!(run_events(&mut app), Vec::new());
}
