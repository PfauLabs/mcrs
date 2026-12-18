use crate::loaded_client::UnloadedClient;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Component, DetectChangesMut, On, Query, With, Without};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    PlayerCommandAction, ServerboundPlayerCommand,
};
use serde::{Deserialize, Serialize};

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PlayerSprinting(pub bool);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PlayerSwimming(pub bool);

pub struct PlayerSprintingPlugin;

impl Plugin for PlayerSprintingPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<Player, PlayerSprinting>() {
            tracing::error!("a player does not require its sprint state: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, PlayerSwimming>() {
            tracing::error!("a player does not require its swim state: {error}");
        }
        app.add_observer(handle_player_command);
    }
}

fn handle_player_command(
    event: On<Received<ServerboundPlayerCommand>>,
    mut players: Query<&mut PlayerSprinting, (With<Owner>, Without<UnloadedClient>)>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let sprinting = match packet.action {
        PlayerCommandAction::StartSprinting => true,
        PlayerCommandAction::StopSprinting => false,
        _ => return,
    };
    if let Ok(mut state) = players.get_mut(event.entity) {
        state.set_if_neq(PlayerSprinting(sprinting));
    }
}
