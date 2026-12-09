use bevy::app::Plugins;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_chunk::PalettedContainer;
#[cfg(not(target_family = "wasm"))]
use mcrs_minecraft_client_fixtures::Server;
use mcrs_minecraft_client_session::{ClientPhysicsTables, GAME_CLIENTBOUND, JoinedGame};
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_network::ConnectionState;
#[cfg(not(target_family = "wasm"))]
use mcrs_minecraft_network::client::{
    ClientConnection, ClientNetworkPlugin, JoinRequest, finish_configuration,
};
use mcrs_minecraft_network::metrics::PacketDispatcher;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_protocol::{Encode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLogin;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{ColumnPos, LocalPos};
#[cfg(not(target_family = "wasm"))]
use std::net::TcpListener;
#[cfg(not(target_family = "wasm"))]
use std::thread;
#[cfg(not(target_family = "wasm"))]
use std::time::Duration;

use crate::client_player_plugin::ClientPlayerPlugin;
use crate::client_world_plugin::ClientWorldPlugin;
use crate::game_mode::GameModePlugin;
use crate::health_packets::{NEW_PLAYER_FOOD, NEW_PLAYER_VITALS};
use crate::local_motion::LocalMotion;
use crate::local_player_plugin::LocalPlayerPlugin;
use crate::movement_input::MovementInput;
use crate::player_at::player_at;
use crate::player_load::PlayerLoad;
use mcrs_minecraft_client_column::{AIR, Column, Section};
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_volume::ColumnLayout;

pub(crate) const FLOOR_TOP: f64 = 16.0;
pub(crate) const OWN_PLAYER: i32 = 7;

pub(crate) fn stone_floor(blocks: &TestBlocks) -> ColumnStore {
    let extent = ColumnLayout {
        min_section_y: 0,
        sections: 2,
    };
    let ground = Section {
        blocks: Box::new([blocks.stone; LocalPos::COUNT]),
        biomes: PalettedContainer::Homogeneous(0),
        states: vec![AIR, blocks.stone],
    };
    let mut columns = ColumnStore::default();
    columns.enter(extent);
    columns.insert(
        ColumnPos::new(0, 0),
        Column::unlit(extent.min_section_y, vec![Some(ground), None]),
    );
    columns
}

pub(crate) fn take_column(app: &mut App, pos: ColumnPos) -> Column {
    let mut columns = app.world_mut().resource_mut::<ColumnStore>();
    let column = columns.get(pos).unwrap().as_ref().clone();
    columns.remove(pos);
    column
}

pub(crate) fn receive<P: Packet + Encode>(app: &mut App, connection: Entity, packet: P) {
    let mut data = Vec::new();
    packet.encode(&mut data).unwrap();
    let trigger = PacketDispatcher::clientbound()
        .with_play(GAME_CLIENTBOUND)
        .dispatch(P::STATE, P::ID, &data)
        .unwrap()
        .unwrap();
    trigger.raise(app.world_mut().commands(), connection, data.into());
    app.world_mut().flush();
}

pub(crate) fn spawn_info(game_mode: GameMode) -> PlayerSpawnInfo {
    PlayerSpawnInfo::new(Id::checked(0, 1).unwrap(), OVERWORLD.into(), game_mode)
}

pub(crate) fn login(game_mode: GameMode) -> ClientboundLogin {
    ClientboundLogin {
        player_id: OWN_PLAYER,
        hardcore: false,
        dimensions: Vec::new(),
        max_players: VarInt(20),
        chunk_radius: VarInt(8),
        simulation_distance: VarInt(8),
        reduced_debug_info: false,
        show_death_screen: true,
        do_limited_crafting: false,
        player_spawn_info: spawn_info(game_mode),
        online_mode: false,
        enforces_secure_chat: false,
    }
}

pub(crate) struct TestSession {
    pub(crate) app: App,
    pub(crate) player: Entity,
    pub(crate) connection: Entity,
}

impl TestSession {
    pub(crate) fn new(position: DVec3) -> Self {
        Self::with_plugins(position, ())
    }

    pub(crate) fn with_plugins<M>(position: DVec3, plugins: impl Plugins<M>) -> Self {
        let mut app = App::new();
        app.add_plugins((
            GameModePlugin,
            ClientPlayerPlugin,
            LocalPlayerPlugin,
            ClientWorldPlugin,
            plugins,
        ));
        let blocks = TestBlocks::new();
        app.insert_resource(stone_floor(&blocks))
            .insert_resource(CurrentRegistries::new(test_registries().clone()))
            .insert_resource(ClientPhysicsTables::new(Tables::new(blocks.table)));
        let player = app
            .world_mut()
            .spawn((
                player_at(position, 0.0, 0.0),
                NEW_PLAYER_VITALS,
                NEW_PLAYER_FOOD,
            ))
            .id();
        let connection = app
            .world_mut()
            .spawn((
                ConnectionState::Game,
                JoinedGame {
                    player_id: OWN_PLAYER,
                    dimensions: Vec::new(),
                },
            ))
            .id();
        Self {
            app,
            player,
            connection,
        }
    }

    pub(crate) fn receive<P: Packet + Encode>(&mut self, packet: P) {
        receive(&mut self.app, self.connection, packet);
    }

    pub(crate) fn end_load(&mut self) {
        self.app
            .world_mut()
            .entity_mut(self.player)
            .insert(PlayerLoad::Loaded);
    }

    pub(crate) fn ticks(&mut self, input: MovementInput, ticks: usize) {
        self.app.insert_resource(input);
        for _ in 0..ticks {
            self.app.world_mut().run_schedule(FixedUpdate);
        }
    }

    pub(crate) fn position(&self) -> DVec3 {
        self.app
            .world()
            .get::<PhysicsTransform>(self.player)
            .unwrap()
            .translation
    }

    pub(crate) fn motion(&self) -> PlayerState {
        self.app.world().get::<LocalMotion>(self.player).unwrap().0
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct Joined {
    pub(crate) app: App,
    pub(crate) server: Server,
    pub(crate) connection: Entity,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn joined(mut app: App) -> Joined {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    app.add_plugins(ClientNetworkPlugin {
        holds_vanilla_pack: false,
        play: None,
    });
    app.world_mut().write_message(JoinRequest {
        server: listener.local_addr().unwrap(),
        username: "Steve".to_owned(),
        profile_id: None,
        view_distance: 8,
    });
    app.update();
    let (mut server, _information) = Server::join(&listener).unwrap();
    let connection = (0..1000)
        .find_map(|_| {
            app.update();
            thread::sleep(Duration::from_millis(10));
            app.world_mut()
                .query_filtered::<Entity, With<ClientConnection>>()
                .single(app.world())
                .ok()
        })
        .expect("the client joins");
    finish_configuration(app.world_mut().commands(), connection);
    app.world_mut().flush();
    app.update();
    let _finished = server.next_frame().unwrap();
    app.world_mut().entity_mut(connection).insert(JoinedGame {
        player_id: OWN_PLAYER,
        dimensions: Vec::new(),
    });
    Joined {
        app,
        server,
        connection,
    }
}
