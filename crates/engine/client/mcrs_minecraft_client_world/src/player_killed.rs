use bevy::prelude::*;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_item::{Text, server_text};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerCombatKill;
use mcrs_minecraft_registries::Named;

use crate::request_respawn::RequestRespawn;
use mcrs_minecraft_client_player::RespawnScreen;
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer};

#[derive(Message, Clone, Debug)]
pub struct PlayerKilled {
    pub message: Text<Named>,
    pub respawn_screen: RespawnScreen,
}

pub(crate) fn on_player_combat_kill(
    event: On<Received<ClientboundPlayerCombatKill<'static>>>,
    connections: Query<&JoinedGame>,
    screen: Query<&RespawnScreen, With<LocalPlayer>>,
    mut killed: MessageWriter<PlayerKilled>,
    mut respawn: MessageWriter<RequestRespawn>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if !connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == packet.player_id.0)
    {
        return;
    }
    let respawn_screen = match screen.single() {
        Ok(screen) => *screen,
        Err(error) => {
            warn!("no single local player for the respawn screen: {error}");
            RespawnScreen::default()
        }
    };
    let message = server_text(&packet.message).unwrap_or_else(|| Text::text(""));
    killed.write(PlayerKilled {
        message,
        respawn_screen,
    });
    if respawn_screen == RespawnScreen::Immediate {
        respawn.write(RequestRespawn);
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use bevy::math::DVec3;
    use mcrs_minecraft_engine_damage::{Dying, Health, InitialHealth, spawn_health};
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_item_shape::NoNames;
    use mcrs_minecraft_item_shape_codec::write_text;
    use mcrs_minecraft_protocol::{Decode, Packet, VarInt};
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerCombatKill;
    use mcrs_minecraft_protocol_serverbound::serverbound::{
        ClientCommandAction, ServerboundClientCommand,
    };
    use mcrs_minecraft_text::RawText;

    use crate::client_world_plugin::ClientWorldPlugin;
    use mcrs_minecraft_client_player::{ClientPlayerPlugin, FoodLevel, RespawnScreen, player_at};
    use mcrs_minecraft_client_session_fixtures::{
        Joined, OWN_PLAYER, TestSession, joined, login, receive,
    };

    fn session() -> TestSession {
        let mut session = TestSession::new(
            (ClientPlayerPlugin, ClientWorldPlugin),
            (
                player_at(DVec3::ZERO, 0.0, 0.0),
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

    #[test]
    fn a_kill_of_the_own_player_without_the_screen_requests_a_respawn_at_once() {
        let session = session();
        let player = session.player;
        let Joined {
            mut app,
            mut server,
            connection,
        } = joined(session.app).unwrap();
        receive(&mut app, connection, &login(GameMode::Survival).unwrap()).unwrap();
        app.world_mut()
            .entity_mut(player)
            .insert(RespawnScreen::Immediate);
        receive(
            &mut app,
            connection,
            &ClientboundPlayerCombatKill {
                player_id: VarInt(OWN_PLAYER),
                message: raw_text("fell").unwrap(),
            },
        )
        .unwrap();
        app.update();
        let request = loop {
            let frame = server.next_frame().unwrap();
            if frame.id == ServerboundClientCommand::ID {
                break ServerboundClientCommand::decode(&mut &frame.body[..]).unwrap();
            }
        };
        assert_eq!(request.action, ClientCommandAction::PerformRespawn);
    }

    #[test]
    fn a_kill_of_the_own_player_keeps_its_health() {
        let mut session = session();
        let health = |session: &TestSession| {
            let player = session.app.world().entity(session.player);
            (
                player.get::<Health>().map(|health| health.state().health),
                player.contains::<Dying>(),
            )
        };

        session
            .receive(ClientboundPlayerCombatKill {
                player_id: VarInt(OWN_PLAYER),
                message: raw_text("fell").unwrap(),
            })
            .unwrap();
        session.app.update();
        assert_eq!(
            health(&session),
            (Some(20.0), false),
            "the kill packet does not change the health of the own player"
        );
    }

    fn raw_text(value: &'static str) -> mcrs_minecraft_protocol::Result<RawText<'static>> {
        let mut scratch = Vec::new();
        let text = mcrs_minecraft_text::Text::<mcrs_minecraft_text::ItemHover>::text(value);
        Ok(write_text(&text, &NoNames, &mut scratch)?.into_owned())
    }
}
