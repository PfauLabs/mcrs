use crate::abilities;
use bevy::prelude::*;
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer, LocalPlayerSpawned};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds, PlayerGameMode, PreviousGameMode};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundEntityEvent, ClientboundGameEvent,
};
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;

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

pub(crate) struct GameModePlugin;

impl Plugin for GameModePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_local_player_spawned);
        app.add_observer(on_game_event);
        app.add_observer(on_entity_event);
        app.add_observer(abilities::on_game_event);
        app.add_observer(abilities::on_player_abilities);
    }
}

fn on_local_player_spawned(
    event: On<LocalPlayerSpawned>,
    player: Query<&PlayerGameMode>,
    mut commands: Commands,
) {
    if let Ok(mode) = player.get(event.entity) {
        commands.entity(event.entity).insert((
            PermissionLevel::default(),
            Abilities::new(mode.0),
            AbilitySpeeds::default(),
        ));
    }
}

fn on_game_event(
    event: On<Received<ClientboundGameEvent>>,
    mut player: Query<(&mut PlayerGameMode, &mut PreviousGameMode), With<LocalPlayer>>,
) {
    if let Some(packet) = event.packet()
        && let GameEventKind::ChangeGameMode(changed) = packet.game_event
        && let Ok((mut mode, mut previous)) = player.single_mut()
        && mode.0 != changed
    {
        previous.set_if_neq(PreviousGameMode(Some(mode.0)));
        mode.0 = changed;
    }
}

fn on_entity_event(
    event: On<Received<ClientboundEntityEvent>>,
    connections: Query<&JoinedGame>,
    mut permission: Query<&mut PermissionLevel, With<LocalPlayer>>,
) {
    if let Some(packet) = event.packet()
        && JoinedGame::is_own_player(&connections, event.entity, packet.entity_id)
        && let Some(level) = PermissionLevel::from_entity_event(packet.entity_status)
        && let Ok(mut permission) = permission.single_mut()
    {
        permission.set_if_neq(level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_client_session::PlayerSpawn;
    use mcrs_minecraft_client_session_fixtures::receive;
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_protocol::ConnectionState;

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
        app.world_mut().spawn(LocalPlayer);
        (app, connection)
    }

    type ModeState = (
        Option<PlayerGameMode>,
        Option<PreviousGameMode>,
        Option<PermissionLevel>,
    );

    fn enter(app: &mut App, mode: GameMode, previous: Option<GameMode>) {
        let world = app.world_mut();
        let player = world
            .query_filtered::<Entity, With<LocalPlayer>>()
            .single(world)
            .unwrap();
        world
            .entity_mut(player)
            .insert((PlayerGameMode(mode), PreviousGameMode(previous)));
        world.trigger(LocalPlayerSpawned {
            entity: player,
            spawn: PlayerSpawn::Login,
        });
        world.flush();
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
        ), With<LocalPlayer>>();
        let (mode, previous, level) = query.single(world).unwrap();
        (mode.copied(), previous.copied(), level.copied())
    }

    #[test]
    fn login_game_events_and_respawn_set_the_mode() {
        let (mut app, connection) = app();
        receive(&mut app, connection, &change(GameMode::Creative)).unwrap();
        assert_eq!(state(&mut app), (None, None, None));

        enter(&mut app, GameMode::Survival, None);
        assert_eq!(
            state(&mut app),
            (
                Some(PlayerGameMode(GameMode::Survival)),
                Some(PreviousGameMode(None)),
                Some(PermissionLevel(0))
            )
        );

        for _ in 0..2 {
            receive(&mut app, connection, &change(GameMode::Creative)).unwrap();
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

        enter(&mut app, GameMode::Adventure, Some(GameMode::Spectator));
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
        enter(&mut app, GameMode::Creative, None);
        receive(
            &mut app,
            connection,
            &ClientboundEntityEvent {
                entity_id: PLAYER_ID + 1,
                entity_status: 28,
            },
        )
        .unwrap();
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
                &ClientboundEntityEvent {
                    entity_id: PLAYER_ID,
                    entity_status: status,
                },
            )
            .unwrap();
            assert_eq!(
                state(&mut app).2,
                Some(PermissionLevel(level)),
                "status {status}"
            );
        }

        enter(&mut app, GameMode::Creative, None);
        assert_eq!(state(&mut app).2, Some(PermissionLevel(0)));
    }
}
