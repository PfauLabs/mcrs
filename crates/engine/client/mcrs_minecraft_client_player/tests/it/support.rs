use bevy::math::DVec3;
use mcrs_minecraft_client_player::{ClientPlayerPlugin, FoodLevel, player_at};
use mcrs_minecraft_client_session_fixtures::TestSession;
use mcrs_minecraft_engine_health::InitialHealth;
use mcrs_minecraft_engine_health::spawn_health;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLogin;
use mcrs_minecraft_wire::Encode;

pub fn session(position: DVec3) -> TestSession {
    let mut session = TestSession::new(
        ClientPlayerPlugin,
        (
            player_at(position, 0.0, 0.0),
            FoodLevel {
                food: 20,
                saturation: 5.0,
            },
        ),
    );
    let world = session.app.world_mut();
    spawn_health(
        world.commands().entity(session.player),
        InitialHealth::new(20.0),
    );
    world.flush();
    session
}

pub fn receive<P: Packet + Encode>(session: &mut TestSession, packet: P) {
    session.receive(packet).unwrap();
    session.app.update();
}

pub fn receive_undecodable_login(session: &mut TestSession) {
    let connection = session.connection;
    session
        .app
        .world_mut()
        .trigger(Received::<ClientboundLogin>::new(
            connection,
            vec![0xff].into(),
        ));
    session.app.update();
}
