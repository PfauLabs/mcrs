use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_client_player::{
    ClientPlayerPlugin, FoodLevel, GameModePlugin, LocalMotion, player_at,
};
use mcrs_minecraft_client_session::{GAME_CLIENTBOUND, JoinedGame};
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_network::ConnectionState;
use mcrs_minecraft_network::metrics::PacketDispatcher;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_protocol::{Encode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLogin;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource_id::Id;

pub const OWN_PLAYER: i32 = 7;

pub fn spawn_info(game_mode: GameMode) -> PlayerSpawnInfo {
    PlayerSpawnInfo::new(Id::checked(0, 1).unwrap(), OVERWORLD.into(), game_mode)
}

pub fn login(game_mode: GameMode) -> ClientboundLogin {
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

pub struct Session {
    pub app: App,
    pub player: Entity,
    connection: Entity,
}

impl Session {
    pub fn new(position: DVec3) -> Self {
        let mut app = App::new();
        app.add_plugins((GameModePlugin, ClientPlayerPlugin))
            .insert_resource(CurrentRegistries::new(test_registries().clone()));
        let player = app
            .world_mut()
            .spawn((
                player_at(position, 0.0, 0.0),
                Vitals::new(20.0),
                FoodLevel {
                    food: 20,
                    saturation: 5.0,
                },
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

    pub fn receive<P: Packet + Encode>(&mut self, packet: P) {
        let mut data = Vec::new();
        packet.encode(&mut data).unwrap();
        let trigger = PacketDispatcher::clientbound()
            .with_play(GAME_CLIENTBOUND)
            .dispatch(P::STATE, P::ID, &data)
            .unwrap()
            .unwrap();
        trigger.raise(
            self.app.world_mut().commands(),
            self.connection,
            data.into(),
        );
        self.app.world_mut().flush();
    }

    pub fn motion(&self) -> PlayerState {
        self.app.world().get::<LocalMotion>(self.player).unwrap().0
    }
}
