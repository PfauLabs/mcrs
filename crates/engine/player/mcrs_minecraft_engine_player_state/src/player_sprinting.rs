use crate::loaded_client::UnloadedClient;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Commands, Component, On, Query, With, Without};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::{BitsValue, EntityDataAppExt};
use mcrs_minecraft_engine_health::Revived;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity_data_index::{SHARED_FLAG_SPRINT, SHARED_FLAGS};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    PlayerCommandAction, ServerboundPlayerCommand,
};
use serde::{Deserialize, Serialize};

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[component(immutable)]
pub struct PlayerSprinting(pub(crate) bool);

impl BitsValue for PlayerSprinting {
    fn bits(&self) -> u8 {
        if self.0 { SHARED_FLAG_SPRINT } else { 0 }
    }
}

impl PlayerSprinting {
    #[must_use]
    pub const fn is_sprinting(self) -> bool {
        self.0
    }
}

pub struct PlayerSprintingPlugin;

impl Plugin for PlayerSprintingPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<Player, PlayerSprinting>() {
            tracing::error!("a player does not require its sprint state: {error}");
        }
        app.entity_data(&[EntityType::Player])
            .bit::<PlayerSprinting>(SHARED_FLAGS);
        app.add_observer(handle_player_command);
        app.add_observer(stop_revived_sprint);
    }
}

fn handle_player_command(
    event: On<Received<ServerboundPlayerCommand>>,
    players: Query<&PlayerSprinting, (With<Owner>, Without<UnloadedClient>)>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let sprinting = match packet.action {
        PlayerCommandAction::StartSprinting => PlayerSprinting(true),
        PlayerCommandAction::StopSprinting => PlayerSprinting(false),
        _ => return,
    };
    if players
        .get(event.entity)
        .is_ok_and(|current| *current != sprinting)
    {
        commands.entity(event.entity).insert(sprinting);
    }
}

fn stop_revived_sprint(
    revived: On<Revived>,
    players: Query<&PlayerSprinting>,
    mut commands: Commands,
) {
    if players
        .get(revived.player)
        .is_ok_and(|sprinting| sprinting.is_sprinting())
    {
        commands
            .entity(revived.player)
            .try_insert(PlayerSprinting(false));
    }
}
