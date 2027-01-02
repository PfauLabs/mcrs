use bevy::app::App;
use bevy::ecs::message::Messages;
use bevy::ecs::prelude::{Commands, DetectChangesMut, Entity, On, Resource};
use bevy::time::{Real, Time};
use mcrs_minecraft_client_connection::{
    ClientNetworkPlugin, ClientSession, ConnectionEnd, ConnectionEnded, JoinRequest, LeaveRequest,
    RegistriesReceived, finish_configuration,
};
use mcrs_minecraft_client_fixtures::Server;
use mcrs_minecraft_client_session::{
    ChunkCacheCenter, JoinedGamePlugin, PlayerViewPlugin, RequestedViewDistance,
};
use mcrs_minecraft_client_session_fixtures::{login, receive};
use mcrs_minecraft_dimension_key::dimension_keys::THE_NETHER;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::client_information::ClientInformation;
use mcrs_minecraft_protocol::configuration::ServerboundFinishConfiguration;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRespawn, ClientboundSetChunkCacheCenter,
};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::VarInt;
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

#[derive(Resource)]
struct Configured(Entity);

fn client(listener: &TcpListener, view_distance: u8) -> App {
    let mut app = App::new();
    app.add_plugins((
        ClientNetworkPlugin {
            holds_vanilla_pack: false,
            play: None,
            account: None,
        },
        PlayerViewPlugin,
    ))
    .insert_resource(RequestedViewDistance(view_distance))
    .init_resource::<Time<Real>>()
    .add_observer(|event: On<RegistriesReceived>, mut commands: Commands| {
        commands.insert_resource(Configured(event.entity));
    });
    join(&mut app, listener, view_distance);
    app
}

fn join(app: &mut App, listener: &TcpListener, view_distance: u8) {
    app.world_mut().write_message(JoinRequest {
        server: listener.local_addr().unwrap(),
        username: "Steve".to_owned(),
        profile_id: None,
        view_distance,
    });
    app.update();
}

fn configured_connection(app: &mut App) -> Entity {
    for _ in 0..1000 {
        app.update();
        if let Some(Configured(connection)) = app.world_mut().remove_resource() {
            return connection;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the client never joined");
}

fn frame(app: &mut App, elapsed_ms: u64, view_distance: u8) {
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .update_with_duration(Duration::from_millis(elapsed_ms));
    app.world_mut()
        .resource_mut::<RequestedViewDistance>()
        .set_if_neq(RequestedViewDistance(view_distance));
    app.update();
}

#[test]
fn a_larger_view_distance_goes_at_once_and_a_smaller_one_after_600_ms() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut app = client(&listener, 8);
    let (mut server, configuration) = Server::join(&listener).unwrap();
    let configured = ClientInformation::decode(&mut &configuration.body[..]).unwrap();
    let connection = configured_connection(&mut app);

    frame(&mut app, 0, 12);
    let world = app.world_mut();
    finish_configuration(world.commands(), connection);
    world.flush();
    app.update();
    assert_eq!(
        server.next_frame().unwrap().id,
        ServerboundFinishConfiguration::ID,
        "a change in the configuration state sends nothing before the play state"
    );
    server.assert_next_information(configured, 12).unwrap();

    let frames: [(u64, u8, Option<u8>); 20] = [
        (16, 13, Some(13)),
        (16, 14, Some(14)),
        (16, 15, Some(15)),
        (16, 16, Some(16)),
        (16, 15, None),
        (16, 12, None),
        (16, 10, None),
        (599, 10, None),
        (1, 10, Some(10)),
        (16, 8, None),
        (500, 9, None),
        (500, 9, None),
        (100, 9, Some(9)),
        (16, 7, None),
        (16, 11, Some(11)),
        (700, 11, None),
        (16, 8, None),
        (16, 11, None),
        (700, 11, None),
        (16, 12, Some(12)),
    ];
    for (elapsed_ms, view_distance, sent) in frames {
        frame(&mut app, elapsed_ms, view_distance);
        if let Some(sent) = sent {
            server.assert_next_information(configured, sent).unwrap();
        }
    }
}

#[test]
fn a_leave_ends_the_session_and_a_second_join_connects_again() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut app = client(&listener, 8);
    let _first = Server::join(&listener).unwrap();
    configured_connection(&mut app);

    app.world_mut().write_message(LeaveRequest);
    app.update();
    let ended: Vec<_> = app
        .world_mut()
        .resource_mut::<Messages<ConnectionEnded>>()
        .drain()
        .map(|ended| ended.reason)
        .collect();
    assert!(matches!(ended[..], [ConnectionEnd::Left]), "{ended:?}");
    let mut sessions = app.world_mut().query::<&ClientSession>();
    assert_eq!(sessions.iter(app.world()).count(), 0);

    join(&mut app, &listener, 8);
    let _second = Server::join(&listener).unwrap();
    configured_connection(&mut app);
}

#[test]
fn the_view_centre_lasts_as_long_as_the_session_in_its_dimension() {
    let mut app = App::new();
    app.add_plugins((JoinedGamePlugin, PlayerViewPlugin))
        .insert_resource(CurrentRegistries::new(test_registries().clone()));
    let connection = app.world_mut().spawn(ConnectionState::Game).id();
    let centre = |app: &mut App| {
        let packet = ClientboundSetChunkCacheCenter {
            x: VarInt(3),
            z: VarInt(-4),
        };
        receive(app, connection, &packet).unwrap();
    };
    let centred = |app: &App| app.world().get::<ChunkCacheCenter>(connection).is_some();
    let joined = login(GameMode::Survival).unwrap();
    receive(&mut app, connection, &joined).unwrap();
    centre(&mut app);

    let mut respawn = ClientboundRespawn {
        player_spawn_info: joined.player_spawn_info,
        data_to_keep: KeptPlayerData::new(),
    };
    receive(&mut app, connection, &respawn).unwrap();
    app.update();
    assert!(centred(&app), "a respawn in the same dimension");

    respawn.player_spawn_info.dimension = THE_NETHER.into();
    receive(&mut app, connection, &respawn).unwrap();
    assert!(!centred(&app), "a change of dimension");

    centre(&mut app);
    app.update();
    assert!(centred(&app));
    *app.world_mut()
        .get_mut::<ConnectionState>(connection)
        .unwrap() = ConnectionState::Configuration;
    app.update();
    assert!(!centred(&app), "a new configuration phase");
}
