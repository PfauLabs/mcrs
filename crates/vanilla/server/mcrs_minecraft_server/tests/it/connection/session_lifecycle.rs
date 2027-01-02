use crate::mock_connection;
use crate::routed_inputs::routed_control;
use crate::support::session_count;
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_bridge::{
    DimInputs, DisconnectProtocolPlugin, HostAnchorRef, SessionConnection,
};
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_login::LoginState;
use mcrs_minecraft_engine_login::login::LoginPlugin;
use mcrs_minecraft_engine_session::{Place, PlayerSession, Session, SessionPlacement};
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerDespawn};
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::uuid::Uuid;

fn make_app() -> App {
    let mut app = App::new();
    app.insert_resource(LoginMode::Offline);
    app.add_plugins(LoginPlugin::default());
    app.init_resource::<mcrs_minecraft_engine_session::PlayerSessionCounter>();
    app.init_resource::<mcrs_minecraft_engine_session::SessionAnchors>();
    app.init_resource::<DimInputs>();
    app.add_plugins(DisconnectProtocolPlugin);
    app.add_message::<InboundPlayerDespawn>();
    app
}

fn insert_accepted_login(app: &mut App, profile: GameProfile) -> Entity {
    let (entity, _outgoing) = mock_connection::spawn_mock_connection(app.world_mut());
    app.world_mut()
        .entity_mut(entity)
        .insert((profile, LoginState::Accepted));
    app.update();
    entity
}

fn fresh_profile() -> GameProfile {
    GameProfile {
        id: Uuid::new_v4(),
        username: "test_player".into(),
        properties: ProfileProperties::default(),
    }
}

fn anchor_of(app: &App, connection: Entity) -> Entity {
    app.world()
        .entity(connection)
        .get::<HostAnchorRef>()
        .expect("login observer attached HostAnchorRef")
        .0
}

fn sessions_named(app: &mut App, username: &str) -> Vec<PlayerSession> {
    app.world_mut()
        .query::<(&Session, &GameProfile)>()
        .iter(app.world())
        .filter(|(_, profile)| profile.username == username)
        .map(|(session, _)| session.0)
        .collect()
}

#[test]
fn login_accepted_spawns_an_unplaced_session_on_the_host_anchor() {
    let mut app = make_app();
    let connection_entity = insert_accepted_login(&mut app, fresh_profile());

    assert_eq!(
        session_count(&mut app),
        1,
        "one session after accepted login"
    );

    let host_anchor = anchor_of(&app, connection_entity);
    let anchor = app
        .world()
        .get_entity(host_anchor)
        .expect("host-anchor entity exists in the world");
    assert_eq!(
        anchor
            .get::<SessionConnection>()
            .expect("the anchor knows its connection")
            .entity(),
        connection_entity
    );
    assert_eq!(
        anchor
            .get::<SessionPlacement>()
            .map(SessionPlacement::place),
        Some(Place::Unplaced)
    );

    let named = sessions_named(&mut app, "test_player");
    assert_eq!(named.len(), 1, "the username names one session");
    assert_ne!(
        named[0],
        PlayerSession(0),
        "session must not be the zero sentinel"
    );
}

#[test]
fn connection_removal_despawns_the_session_and_routes_despawn_via_lifecycle() {
    let mut app = make_app();
    let connection_entity = insert_accepted_login(&mut app, fresh_profile());
    let host_anchor = anchor_of(&app, connection_entity);

    let current_dim = Entity::from_raw_u32(77).expect("nonzero");
    app.world_mut()
        .resource_mut::<DimInputs>()
        .insert(current_dim);
    let session = app
        .world()
        .get::<Session>(host_anchor)
        .expect("session present")
        .0;
    app.world_mut()
        .get_mut::<SessionPlacement>(host_anchor)
        .expect("placement present")
        .set(Place::InDim(current_dim));

    app.world_mut().despawn(connection_entity);

    app.update();

    assert_eq!(session_count(&mut app), 0, "no session left after cleanup");

    assert!(
        app.world().get_entity(host_anchor).is_err(),
        "host-anchor entity despawned after cleanup",
    );

    assert!(
        sessions_named(&mut app, "test_player").is_empty(),
        "the username names no session after cleanup",
    );

    let despawn_msgs = routed_control(app.world_mut(), current_dim);
    assert_eq!(
        despawn_msgs.len(),
        1,
        "exactly one despawn routed to control channel",
    );
    match despawn_msgs[0] {
        mcrs_minecraft_engine_channel::ToDim::Despawn(InboundPlayerDespawn { session: sess }) => {
            assert_eq!(
                *sess, session,
                "despawn must carry the real session so the dim can evict its DimPlayerIndex entry"
            );
        }
        other => panic!("expected ToDim::Despawn, got {other:?}"),
    }
}

#[test]
fn the_end_of_one_connection_keeps_the_other_session_of_the_same_name() {
    let mut app = make_app();
    let first = insert_accepted_login(&mut app, fresh_profile());
    let second = insert_accepted_login(&mut app, fresh_profile());
    let second_session = app
        .world()
        .get::<Session>(anchor_of(&app, second))
        .expect("session present")
        .0;

    app.world_mut().despawn(first);

    assert_eq!(
        sessions_named(&mut app, "test_player"),
        vec![second_session]
    );
}

#[test]
fn a_plugin_that_ends_the_connection_at_its_new_session_leaves_no_session() {
    let mut app = make_app();
    app.add_observer(
        |added: On<Add<Session>>,
         connections: Query<&SessionConnection>,
         mut commands: Commands| {
            let connection = connections.get(added.event().entity).unwrap().entity();
            commands.entity(connection).try_despawn();
        },
    );
    let connection = insert_accepted_login(&mut app, fresh_profile());

    assert!(app.world().get_entity(connection).is_err());
    assert_eq!(session_count(&mut app), 0);
}

#[test]
fn login_observer_no_ops_for_non_accepted_login_states() {
    let mut app = make_app();
    let entity = app.world_mut().spawn_empty().id();

    app.world_mut()
        .entity_mut(entity)
        .insert((fresh_profile(), LoginState::AwaitingDeparture));
    app.update();

    assert_eq!(
        session_count(&mut app),
        0,
        "no session for non-Accepted login state",
    );
    assert!(
        app.world().entity(entity).get::<HostAnchorRef>().is_none(),
        "no HostAnchorRef attached for non-Accepted login state",
    );
}
