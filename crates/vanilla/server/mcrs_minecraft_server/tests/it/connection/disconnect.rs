use bevy_app::App;
use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_bridge::{
    DimInputs, DisconnectProtocolPlugin, HostAnchorRef, SessionBundle,
};
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_dimension::DimDespawnQueue;
use mcrs_minecraft_engine_session::{Place, PlayerSessionCounter, SessionPlacement};
use mcrs_minecraft_engine_shared::{InboundPlayerDespawn, InboundPlayerSpawn};

use crate::mock_connection;
use crate::support::session_count;

fn build_app(dim: Entity) -> App {
    let mut app = App::new();
    app.add_message::<InboundPlayerSpawn>();
    app.add_message::<InboundPlayerDespawn>();
    app.init_resource::<PlayerSessionCounter>();
    app.init_resource::<DimInputs>();
    app.init_resource::<DimDespawnQueue>();
    app.add_plugins(DisconnectProtocolPlugin);
    app.world_mut().resource_mut::<DimInputs>().insert(dim);
    app
}

fn connect(app: &mut App, place: Place) -> Entity {
    let session = app
        .world_mut()
        .resource_mut::<PlayerSessionCounter>()
        .next();
    let host_anchor = app
        .world_mut()
        .spawn(SessionBundle::placed(
            session,
            SessionPlacement::new(place, 0),
        ))
        .id();
    let (raw, _outgoing) = mock_connection::make_mock_raw_connection();
    app.world_mut()
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            HostAnchorRef(host_anchor),
        ))
        .id()
}

fn close(app: &mut App, connection: Entity) {
    app.world_mut()
        .entity_mut(connection)
        .remove::<ServerSideConnection>();
}

fn despawn_count(app: &App, dim: Entity) -> usize {
    app.world()
        .resource::<DimInputs>()
        .control(dim)
        .iter()
        .filter(|message| matches!(message, ToDim::Despawn(..)))
        .count()
}

#[test]
fn every_disconnect_of_a_mass_disconnect_is_cleaned_up_at_once() {
    let dim = Entity::from_raw_u32(900).unwrap();
    let mut app = build_app(dim);
    let connections: Vec<Entity> = (0..100)
        .map(|_| connect(&mut app, Place::InDim(dim)))
        .collect();

    for &connection in &connections {
        close(&mut app, connection);
    }

    assert_eq!(despawn_count(&app, dim), 100);
    assert_eq!(session_count(&mut app), 0, "every session is despawned");
    assert!(
        connections
            .iter()
            .all(|&connection| app.world().get_entity(connection).is_err()),
        "every disconnected connection entity is despawned",
    );
}

#[test]
fn disconnect_while_joining_despawns_in_dimension_and_loses_session() {
    let dim = Entity::from_raw_u32(402).unwrap();
    let mut app = build_app(dim);
    let connection = connect(&mut app, Place::Joining(dim));

    close(&mut app, connection);

    assert_eq!(despawn_count(&app, dim), 1);
    assert_eq!(session_count(&mut app), 0, "the session is despawned");
    assert!(
        app.world().get_entity(connection).is_err(),
        "the disconnected connection entity is despawned",
    );
}

#[test]
fn disconnect_before_session_despawns_the_connection_entity() {
    let dim = Entity::from_raw_u32(403).unwrap();
    let mut app = build_app(dim);
    let (raw, _outgoing) = mock_connection::make_mock_raw_connection();
    let connection = app
        .world_mut()
        .spawn(ServerSideConnection { raw: Box::new(raw) })
        .id();

    close(&mut app, connection);

    assert!(
        app.world().get_entity(connection).is_err(),
        "a connection without a session is despawned on disconnect",
    );
}
