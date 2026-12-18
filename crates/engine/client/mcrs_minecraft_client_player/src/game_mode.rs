use crate::abilities;
use bevy::prelude::*;
use mcrs_minecraft_client_connection::ConnectionEnded;
use mcrs_minecraft_client_session::{JoinedGame, Player, SessionSet, session_boundary};
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_game_mode::{Abilities, PlayerGameMode, PreviousGameMode};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundEntityEvent, ClientboundGameEvent, ClientboundLogin, ClientboundRespawn,
};
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct PermissionLevel(pub u8);

impl PermissionLevel {
    pub const GAMEMASTERS: Self = Self(2);

    const FIRST_EVENT: i8 = 24;
    const OWNERS: u8 = 4;

    pub fn from_entity_event(status: i8) -> Option<Self> {
        let level = u8::try_from(status.checked_sub(Self::FIRST_EVENT)?).ok()?;
        (level <= Self::OWNERS).then_some(Self(level))
    }
}

pub struct GameModePlugin;

impl Plugin for GameModePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeatherLevel>()
            .add_message::<ConnectionEnded>()
            .add_observer(on_login)
            .add_observer(on_respawn)
            .add_observer(on_game_event)
            .add_observer(on_entity_event)
            .add_observer(abilities::on_game_event)
            .add_observer(abilities::on_player_abilities)
            .add_systems(
                Update,
                reset_weather
                    .in_set(SessionSet::Clear)
                    .run_if(session_boundary),
            );
    }
}

fn on_login(
    event: On<Received<ClientboundLogin>>,
    player: Query<Entity, With<Player>>,
    commands: Commands,
) {
    if let Some(login) = event.packet() {
        spawned(&login.player_spawn_info, player, commands);
    }
}

fn on_respawn(
    event: On<Received<ClientboundRespawn>>,
    player: Query<Entity, With<Player>>,
    mut weather: ResMut<WeatherLevel>,
    commands: Commands,
) {
    if let Some(respawn) = event.packet() {
        weather.set_if_neq(WeatherLevel::default());
        spawned(&respawn.player_spawn_info, player, commands);
    }
}

fn spawned(info: &PlayerSpawnInfo, player: Query<Entity, With<Player>>, mut commands: Commands) {
    if let Ok(player) = player.single() {
        commands.entity(player).insert((
            PlayerGameMode(info.game_mode),
            PreviousGameMode(info.prev_game_mode.0),
            PermissionLevel::default(),
            Abilities::new(info.game_mode),
        ));
    }
}

fn on_game_event(
    event: On<Received<ClientboundGameEvent>>,
    mut player: Query<(&mut PlayerGameMode, &mut PreviousGameMode), With<Player>>,
    mut weather: ResMut<WeatherLevel>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    match packet.game_event {
        GameEventKind::ChangeGameMode(changed) => {
            if let Ok((mut mode, mut previous)) = player.single_mut()
                && mode.0 != changed
            {
                previous.set_if_neq(PreviousGameMode(Some(mode.0)));
                mode.0 = changed;
            }
        }
        GameEventKind::BeginRaining => {
            let mut next = *weather;
            next.rain = 1.0;
            weather.set_if_neq(next);
        }
        GameEventKind::EndRaining => {
            weather.set_if_neq(WeatherLevel::default());
        }
        GameEventKind::RainLevelChange(value) if value.is_finite() => {
            let mut next = *weather;
            next.rain = value.clamp(0.0, 1.0);
            weather.set_if_neq(next);
        }
        GameEventKind::ThunderLevelChange(value) if value.is_finite() => {
            let mut next = *weather;
            next.thunder = value.clamp(0.0, 1.0);
            weather.set_if_neq(next);
        }
        _ => {}
    }
}

fn reset_weather(mut weather: ResMut<WeatherLevel>) {
    weather.set_if_neq(WeatherLevel::default());
}

fn on_entity_event(
    event: On<Received<ClientboundEntityEvent>>,
    connections: Query<&JoinedGame>,
    mut permission: Query<&mut PermissionLevel, With<Player>>,
) {
    if let Some(packet) = event.packet()
        && connections
            .get(event.entity)
            .is_ok_and(|joined| joined.player_id == packet.entity_id)
        && let Some(level) = PermissionLevel::from_entity_event(packet.entity_status)
        && let Ok(mut permission) = permission.single_mut()
    {
        permission.set_if_neq(level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_engine_packet_events::PacketDispatcher;
    use mcrs_minecraft_game_mode::{GameMode, OptGameMode};
    use mcrs_minecraft_protocol::ConnectionState;
    use mcrs_minecraft_protocol::{Encode, Packet, VarInt};
    use mcrs_minecraft_resource_id::Id;

    const PLAYER_ID: i32 = 7;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(GameModePlugin);
        let connection = app
            .world_mut()
            .spawn((
                ConnectionState::Game,
                JoinedGame {
                    player_id: PLAYER_ID,
                    dimensions: Vec::new(),
                },
            ))
            .id();
        app.world_mut().spawn(Player);
        (app, connection)
    }

    fn receive<P: Packet + Encode>(app: &mut App, connection: Entity, packet: P) {
        let mut data = Vec::new();
        packet.encode(&mut data).unwrap();
        let trigger = PacketDispatcher::clientbound()
            .with_play(mcrs_minecraft_client_session::GAME_CLIENTBOUND)
            .dispatch(P::STATE, P::ID, &data)
            .unwrap()
            .unwrap();
        trigger.raise(app.world_mut().commands(), connection, data.into());
        app.world_mut().flush();
    }

    type ModeState = (
        Option<PlayerGameMode>,
        Option<PreviousGameMode>,
        Option<PermissionLevel>,
    );

    fn spawn_info(mode: GameMode, previous: Option<GameMode>) -> PlayerSpawnInfo {
        let overworld = Id::checked(0, 1).unwrap();
        PlayerSpawnInfo {
            prev_game_mode: OptGameMode(previous),
            ..PlayerSpawnInfo::new(
                overworld,
                mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD.into(),
                mode,
            )
        }
    }

    fn login(mode: GameMode, previous: Option<GameMode>) -> ClientboundLogin {
        ClientboundLogin {
            player_id: PLAYER_ID,
            hardcore: false,
            dimensions: Vec::new(),
            max_players: VarInt(20),
            chunk_radius: VarInt(8),
            simulation_distance: VarInt(8),
            reduced_debug_info: false,
            show_death_screen: true,
            do_limited_crafting: false,
            player_spawn_info: spawn_info(mode, previous),
            online_mode: false,
            enforces_secure_chat: false,
        }
    }

    fn change(mode: GameMode) -> ClientboundGameEvent {
        ClientboundGameEvent {
            game_event: GameEventKind::ChangeGameMode(mode),
        }
    }

    fn state(app: &mut App) -> ModeState {
        let world = app.world_mut();
        let mut query = world.query_filtered::<(
            Option<&PlayerGameMode>,
            Option<&PreviousGameMode>,
            Option<&PermissionLevel>,
        ), With<Player>>();
        let (mode, previous, level) = query.single(world).unwrap();
        (mode.copied(), previous.copied(), level.copied())
    }

    #[test]
    fn login_game_events_and_respawn_set_the_mode() {
        let (mut app, connection) = app();
        receive(&mut app, connection, change(GameMode::Creative));
        assert_eq!(state(&mut app), (None, None, None));

        receive(&mut app, connection, login(GameMode::Survival, None));
        assert_eq!(
            state(&mut app),
            (
                Some(PlayerGameMode(GameMode::Survival)),
                Some(PreviousGameMode(None)),
                Some(PermissionLevel(0))
            )
        );

        for _ in 0..2 {
            receive(&mut app, connection, change(GameMode::Creative));
            assert_eq!(
                state(&mut app),
                (
                    Some(PlayerGameMode(GameMode::Creative)),
                    Some(PreviousGameMode(Some(GameMode::Survival))),
                    Some(PermissionLevel(0))
                ),
                "a change to the same mode keeps the previous one"
            );
        }

        receive(
            &mut app,
            connection,
            ClientboundRespawn {
                player_spawn_info: spawn_info(GameMode::Adventure, Some(GameMode::Spectator)),
                data_to_keep: 0,
            },
        );
        assert_eq!(
            state(&mut app),
            (
                Some(PlayerGameMode(GameMode::Adventure)),
                Some(PreviousGameMode(Some(GameMode::Spectator))),
                Some(PermissionLevel(0))
            )
        );
    }

    #[test]
    fn only_the_local_players_entity_event_sets_the_permission() {
        let (mut app, connection) = app();
        receive(&mut app, connection, login(GameMode::Creative, None));
        receive(
            &mut app,
            connection,
            ClientboundEntityEvent {
                entity_id: PLAYER_ID + 1,
                entity_status: 28,
            },
        );
        assert_eq!(state(&mut app).2, Some(PermissionLevel(0)));

        for (status, level) in [
            (26, 2),
            (24, 0),
            (28, 4),
            (23, 4),
            (29, 4),
            (25, 1),
            (27, 3),
        ] {
            receive(
                &mut app,
                connection,
                ClientboundEntityEvent {
                    entity_id: PLAYER_ID,
                    entity_status: status,
                },
            );
            assert_eq!(
                state(&mut app).2,
                Some(PermissionLevel(level)),
                "status {status}"
            );
        }

        receive(
            &mut app,
            connection,
            ClientboundRespawn {
                player_spawn_info: spawn_info(GameMode::Creative, None),
                data_to_keep: 0,
            },
        );
        assert_eq!(state(&mut app).2, Some(PermissionLevel(0)));
    }

    #[test]
    fn game_event_rain_and_thunder_update_weather_level_and_reset_on_disconnect() {
        let (mut app, connection) = app();
        let level = |app: &App| *app.world().resource::<WeatherLevel>();
        assert_eq!(level(&app), WeatherLevel::default());

        receive(
            &mut app,
            connection,
            ClientboundGameEvent {
                game_event: GameEventKind::BeginRaining,
            },
        );
        assert_eq!(
            level(&app),
            WeatherLevel {
                rain: 1.0,
                thunder: 0.0,
            }
        );

        receive(
            &mut app,
            connection,
            ClientboundGameEvent {
                game_event: GameEventKind::RainLevelChange(1.75),
            },
        );
        receive(
            &mut app,
            connection,
            ClientboundGameEvent {
                game_event: GameEventKind::ThunderLevelChange(0.6),
            },
        );
        assert_eq!(
            level(&app),
            WeatherLevel {
                rain: 1.0,
                thunder: 0.6,
            }
        );

        receive(
            &mut app,
            connection,
            ClientboundGameEvent {
                game_event: GameEventKind::RainLevelChange(f32::NAN),
            },
        );
        receive(
            &mut app,
            connection,
            ClientboundGameEvent {
                game_event: GameEventKind::ThunderLevelChange(-0.25),
            },
        );
        assert_eq!(
            level(&app),
            WeatherLevel {
                rain: 1.0,
                thunder: 0.0,
            }
        );

        receive(
            &mut app,
            connection,
            ClientboundGameEvent {
                game_event: GameEventKind::EndRaining,
            },
        );
        assert_eq!(level(&app), WeatherLevel::default());

        receive(
            &mut app,
            connection,
            ClientboundGameEvent {
                game_event: GameEventKind::RainLevelChange(0.8),
            },
        );
        receive(
            &mut app,
            connection,
            ClientboundGameEvent {
                game_event: GameEventKind::ThunderLevelChange(0.4),
            },
        );
        assert_eq!(
            level(&app),
            WeatherLevel {
                rain: 0.8,
                thunder: 0.4,
            }
        );

        app.world_mut().write_message(ConnectionEnded {
            reason: mcrs_minecraft_client_connection::ConnectionEnd::Left,
        });
        app.update();
        assert_eq!(level(&app), WeatherLevel::default());
    }

    #[test]
    fn respawn_resets_weather_level() {
        let (mut app, connection) = app();
        receive(
            &mut app,
            connection,
            ClientboundGameEvent {
                game_event: GameEventKind::RainLevelChange(0.9),
            },
        );
        receive(
            &mut app,
            connection,
            ClientboundGameEvent {
                game_event: GameEventKind::ThunderLevelChange(0.5),
            },
        );
        assert_eq!(
            *app.world().resource::<WeatherLevel>(),
            WeatherLevel {
                rain: 0.9,
                thunder: 0.5,
            }
        );

        receive(
            &mut app,
            connection,
            ClientboundRespawn {
                player_spawn_info: spawn_info(GameMode::Survival, None),
                data_to_keep: 0,
            },
        );
        assert_eq!(
            *app.world().resource::<WeatherLevel>(),
            WeatherLevel::default()
        );
    }
}
