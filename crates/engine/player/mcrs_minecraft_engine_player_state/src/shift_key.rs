use crate::loaded_client::UnloadedClient;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Commands, Component, Entity, On, Query, With, Without};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::{BitsValue, EntityDataAppExt};
use mcrs_minecraft_engine_health::Revived;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity_data_index::{SHARED_FLAG_SHIFT, SHARED_FLAGS};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundInteract, ServerboundPlayerInput,
};
use serde::{Deserialize, Serialize};

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[component(immutable)]
pub struct ShiftKey(pub bool);

impl BitsValue for ShiftKey {
    fn bits(&self) -> u8 {
        if self.0 { SHARED_FLAG_SHIFT } else { 0 }
    }
}

pub struct ShiftKeyPlugin;

impl Plugin for ShiftKeyPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<Player, ShiftKey>() {
            tracing::error!("a player does not require its shift key state: {error}");
        }
        app.entity_data(&[EntityType::Player])
            .bit::<ShiftKey>(SHARED_FLAGS);
        app.add_observer(handle_player_input);
        app.add_observer(handle_interact);
        app.add_observer(release_revived_shift);
    }
}

fn handle_player_input(
    event: On<Received<ServerboundPlayerInput>>,
    players: Query<&ShiftKey, (With<Owner>, Without<UnloadedClient>)>,
    commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    set_shift(&players, commands, event.entity, packet.input.shift());
}

fn handle_interact(
    event: On<Received<ServerboundInteract>>,
    players: Query<&ShiftKey, (With<Owner>, Without<UnloadedClient>)>,
    commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    set_shift(
        &players,
        commands,
        event.entity,
        packet.using_secondary_action,
    );
}

fn release_revived_shift(revived: On<Revived>, players: Query<&ShiftKey>, mut commands: Commands) {
    if players.get(revived.player).is_ok_and(|held| held.0) {
        commands.entity(revived.player).try_insert(ShiftKey(false));
    }
}

fn set_shift(
    players: &Query<&ShiftKey, (With<Owner>, Without<UnloadedClient>)>,
    mut commands: Commands,
    entity: Entity,
    shift: bool,
) {
    if players.get(entity).is_ok_and(|held| held.0 != shift) {
        commands.entity(entity).try_insert(ShiftKey(shift));
    }
}
