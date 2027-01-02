use crate::routed_inputs::routed_control;
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Query, ResMut};
use mcrs_minecraft_engine_bridge::{
    BridgeFrames, Departing, DimInputs, DisconnectProtocolPlugin, OutboundQueue, PendingConnections,
};
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_channel::{ClientOutput, DimDelivered, ToDim};
use mcrs_minecraft_engine_connection::server_side_connection_event::Leave;
use mcrs_minecraft_engine_connection::{BridgeTelemetry, ServerSideConnection};
use mcrs_minecraft_engine_edge::{disconnect_players, receive_dim_outputs};
use mcrs_minecraft_engine_packet_events::PacketIds;
use mcrs_minecraft_engine_session::{Place, PlayerSession, Session};
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerDespawn, InboundPlayerSpawn};
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::Text;

use crate::mock_connection;
use crate::support::session_count;

fn build_app(dim: Entity) -> App {
    let mut app = App::new();
    app.add_message::<DimDelivered>();
    app.add_message::<InboundPlayerSpawn>();
    app.add_message::<InboundPlayerDespawn>();
    app.add_message::<OutboundPlayerPacket>();
    app.init_resource::<BridgeTelemetry>();
    app.init_resource::<BridgeFrames>();
    app.init_resource::<mcrs_minecraft_engine_connection::TickWake>();
    app.init_resource::<PendingConnections>();
    app.init_resource::<DimInputs>();
    app.add_plugins(DisconnectProtocolPlugin);
    app.init_resource::<Leaves>();
    app.add_observer(
        |leave: On<Leave>, sessions: Query<&Session>, mut leaves: ResMut<Leaves>| {
            leaves.0.push((leave.profile.id, sessions.iter().len()));
        },
    );
    app.world_mut().resource_mut::<DimInputs>().insert(dim);
    app
}

fn connect(app: &mut App, place: Place) -> Entity {
    let world = app.world_mut();
    let (connection, _outgoing) = mock_connection::spawn_mock_connection(world);
    mock_connection::register_player_at(world, connection, place);
    connection
}

fn despawn_count(app: &mut App, dim: Entity) -> usize {
    routed_control(app.world_mut(), dim)
        .into_iter()
        .filter(|message| matches!(message, ToDim::Despawn(..)))
        .count()
}

fn departing_sessions(app: &mut App) -> Vec<PlayerSession> {
    app.world_mut()
        .query::<&Departing>()
        .iter(app.world())
        .map(|departing| departing.session)
        .collect()
}

fn deliver(app: &mut App, dim: Entity, client: ClientOutput) {
    app.world_mut()
        .resource_mut::<Messages<DimDelivered>>()
        .write(DimDelivered {
            dim,
            client,
            departures: Vec::new(),
            unobserved: PacketIds::default(),
        });
    receive_dim_outputs(app.world_mut());
}

#[derive(Resource, Debug, Default, PartialEq)]
struct Leaves(Vec<(Uuid, usize)>);

#[test]
fn every_disconnect_of_a_mass_disconnect_is_cleaned_up_at_once() {
    let dim = Entity::from_raw_u32(900).unwrap();
    let mut app = build_app(dim);
    let connections: Vec<Entity> = (0..100)
        .map(|_| connect(&mut app, Place::InDim(dim)))
        .collect();

    for connection in connections {
        app.world_mut().despawn(connection);
    }

    assert_eq!(despawn_count(&mut app, dim), 100);
    assert_eq!(session_count(&mut app), 0, "every session is despawned");
}

#[test]
fn disconnect_while_joining_despawns_in_dimension_and_loses_session() {
    let dim = Entity::from_raw_u32(402).unwrap();
    let mut app = build_app(dim);
    let connection = connect(&mut app, Place::Joining(dim));

    app.world_mut().despawn(connection);

    assert_eq!(despawn_count(&mut app, dim), 1);
    assert_eq!(session_count(&mut app), 0, "the session is despawned");
}

#[test]
fn a_closed_dimension_disconnects_its_players_and_announces_each_leave_once_the_dimension_reports_it()
 {
    let dim = Entity::from_raw_u32(403).unwrap();
    for place in [Place::Joining(dim), Place::InDim(dim)] {
        let mut app = build_app(dim);
        let world = app.world_mut();
        let (mut raw, mut outgoing) = mock_connection::make_mock_raw_connection();
        mock_connection::bring_client_to(ConnectionState::Game, &mut raw, &mut outgoing);
        let connection = world
            .spawn((
                ServerSideConnection { raw: Box::new(raw) },
                OutboundQueue::default(),
            ))
            .id();
        let (anchor, _) = mock_connection::register_player_at(world, connection, place);
        let id = Uuid::from_u128(1);
        let profile = GameProfile {
            id,
            username: "leaver".into(),
            properties: ProfileProperties::default(),
        };
        world.entity_mut(anchor).insert(profile);

        disconnect_players(world, &[dim]);

        assert!(world.get_entity(connection).is_err(), "{place:?}");
        assert_eq!(
            mock_connection::play_disconnect_reason(&mock_connection::received_frames(
                &mut outgoing
            )),
            Text::text("The dimension closed."),
            "{place:?}"
        );
        assert_eq!(despawn_count(&mut app, dim), 1, "{place:?}");
        assert_eq!(app.world().resource::<Leaves>(), &Leaves::default());
        let sessions = departing_sessions(&mut app);
        deliver(
            &mut app,
            dim,
            ClientOutput {
                left: sessions.clone(),
                ..Default::default()
            },
        );
        let once = Leaves(vec![(id, 0)]);
        assert_eq!(app.world().resource::<Leaves>(), &once, "{place:?}");
        deliver(
            &mut app,
            dim,
            ClientOutput {
                released: sessions,
                ..Default::default()
            },
        );
        assert_eq!(app.world().resource::<Leaves>(), &once, "{place:?}");
    }
}

#[test]
fn leaves_are_announced_in_the_order_the_dimension_reported_them() {
    let dim = Entity::from_raw_u32(404).unwrap();
    let mut app = build_app(dim);
    let ids = [1, 2, 3, 4].map(Uuid::from_u128);
    let connections: Vec<Entity> = ids
        .iter()
        .map(|&id| {
            let world = app.world_mut();
            let (connection, _outgoing) = mock_connection::spawn_mock_connection(world);
            let (anchor, _) =
                mock_connection::register_player_at(world, connection, Place::InDim(dim));
            world.entity_mut(anchor).insert(GameProfile {
                id,
                username: "player".into(),
                properties: ProfileProperties::default(),
            });
            connection
        })
        .collect();
    for connection in connections {
        app.world_mut().despawn(connection);
    }
    let mut sessions: Vec<(Uuid, PlayerSession)> = app
        .world_mut()
        .query::<&Departing>()
        .iter(app.world())
        .map(|departing| (departing.profile.id, departing.session))
        .collect();
    sessions.sort_by_key(|&(id, _)| id);
    let reported: Vec<PlayerSession> = sessions.iter().map(|&(_, session)| session).collect();

    for left in [&reported[..1], &reported[1..]] {
        deliver(
            &mut app,
            dim,
            ClientOutput {
                left: left.to_vec(),
                ..Default::default()
            },
        );
    }

    let order: Vec<Uuid> = app
        .world()
        .resource::<Leaves>()
        .0
        .iter()
        .map(|&(id, _)| id)
        .collect();
    assert_eq!(order, ids);
}
