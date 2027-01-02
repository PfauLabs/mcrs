use anyhow::Context as _;
use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ecs::observer::On;
use bevy::ecs::query::With;
use bevy::ecs::system::Commands;
use mcrs_minecraft_client_connection::{
    ClientConnection, ClientNetworkPlugin, JoinRequest, RegistriesReceived, finish_configuration,
};
use mcrs_minecraft_client_fixtures::Server;
use mcrs_minecraft_client_session::{GAME_CLIENTBOUND, JoinedGame};
use mcrs_minecraft_protocol::ConnectionState;
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use crate::login::OWN_PLAYER;

pub struct Joined {
    pub app: App,
    pub server: Server,
    pub connection: Entity,
}

pub fn joined(mut app: App) -> anyhow::Result<Joined> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    app.add_plugins(ClientNetworkPlugin {
        holds_vanilla_pack: false,
        play: Some(GAME_CLIENTBOUND),
        account: None,
    });
    app.add_observer(|event: On<RegistriesReceived>, commands: Commands| {
        finish_configuration(commands, event.entity);
    });
    app.world_mut().write_message(JoinRequest {
        server: listener.local_addr()?,
        username: "Steve".to_owned(),
        profile_id: None,
        view_distance: 8,
    });
    app.update();
    let (mut server, _information) = Server::join(&listener)?;
    let connection = (0..1000)
        .find_map(|_| {
            app.update();
            thread::sleep(Duration::from_millis(10));
            app.world_mut()
                .query_filtered::<(Entity, &ConnectionState), With<ClientConnection>>()
                .iter(app.world())
                .find_map(|(entity, state)| (*state == ConnectionState::Game).then_some(entity))
        })
        .context("the client joins")?;
    let _finished = server.next_frame()?;
    app.world_mut().entity_mut(connection).insert(JoinedGame {
        player_id: OWN_PLAYER,
        dimensions: Vec::new(),
    });
    Ok(Joined {
        app,
        server,
        connection,
    })
}
