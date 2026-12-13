use crate::loaded_client::UnloadedClient;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Component, DetectChangesMut, Entity, On, Query, With, Without};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundInteract, ServerboundPlayerInput,
};
use serde::{Deserialize, Serialize};

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ShiftKey(pub bool);

pub struct ShiftKeyPlugin;

impl Plugin for ShiftKeyPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<Player, ShiftKey>() {
            tracing::error!("a player does not require its shift key state: {error}");
        }
        app.add_observer(handle_player_input);
        app.add_observer(handle_interact);
    }
}

fn handle_player_input(
    event: On<Received<ServerboundPlayerInput>>,
    mut players: Query<&mut ShiftKey, (With<Owner>, Without<UnloadedClient>)>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    set_shift(players.reborrow(), event.entity, packet.input.shift());
}

fn handle_interact(
    event: On<Received<ServerboundInteract>>,
    mut players: Query<&mut ShiftKey, (With<Owner>, Without<UnloadedClient>)>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    set_shift(
        players.reborrow(),
        event.entity,
        packet.using_secondary_action,
    );
}

fn set_shift(
    mut players: Query<'_, '_, &mut ShiftKey, (With<Owner>, Without<UnloadedClient>)>,
    entity: Entity,
    shift: bool,
) {
    if let Ok(mut state) = players.get_mut(entity) {
        state.set_if_neq(ShiftKey(shift));
    }
}
