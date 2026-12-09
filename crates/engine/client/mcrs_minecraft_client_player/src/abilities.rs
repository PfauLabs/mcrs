use bevy::prelude::*;
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_network::event::Received;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundGameEvent, ClientboundLogin, ClientboundPlayerAbilities, ClientboundRespawn,
};
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;

use crate::local_motion::{LocalMotion, flight_after_change};
use mcrs_minecraft_client_session::Player;

#[must_use]
pub(crate) fn received(abilities: Abilities, packet: ClientboundPlayerAbilities) -> Abilities {
    Abilities {
        invulnerable: packet.invulnerable,
        may_fly: packet.may_fly,
        instant_build: packet.instant_build,
        flying_speed: packet.flying_speed,
        walking_speed: packet.walking_speed,
        ..abilities
    }
}

pub(crate) fn on_login(
    event: On<Received<ClientboundLogin>>,
    player: Query<Entity, With<Player>>,
    commands: Commands,
) {
    if let Some(login) = event.packet() {
        spawned(&login.player_spawn_info, player, commands);
    }
}

pub(crate) fn on_respawn(
    event: On<Received<ClientboundRespawn>>,
    player: Query<Entity, With<Player>>,
    commands: Commands,
) {
    if let Some(respawn) = event.packet() {
        spawned(&respawn.player_spawn_info, player, commands);
    }
}

fn spawned(info: &PlayerSpawnInfo, player: Query<Entity, With<Player>>, mut commands: Commands) {
    if let Ok(player) = player.single() {
        commands
            .entity(player)
            .insert(Abilities::new(info.game_mode));
    }
}

pub(crate) fn on_game_event(
    event: On<Received<ClientboundGameEvent>>,
    mut abilities: Query<&mut Abilities, With<Player>>,
    mut motion: Query<&mut LocalMotion, With<Player>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let GameEventKind::ChangeGameMode(mode) = packet.game_event else {
        return;
    };
    if let Ok(mut abilities) = abilities.single_mut() {
        let next = abilities.changed_to(mode);
        abilities.set_if_neq(next);
    }
    if let Ok(motion) = motion.single_mut() {
        let flying = flight_after_change(mode, motion.0.flight0);
        motion
            .map_unchanged(|motion| &mut motion.0.flight0)
            .set_if_neq(flying);
    }
}

pub(crate) fn on_player_abilities(
    event: On<Received<ClientboundPlayerAbilities>>,
    mut abilities: Query<&mut Abilities, With<Player>>,
    mut motion: Query<&mut LocalMotion, With<Player>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if let Ok(mut abilities) = abilities.single_mut() {
        let next = received(*abilities, packet);
        abilities.set_if_neq(next);
    }
    if let Ok(motion) = motion.single_mut() {
        motion
            .map_unchanged(|motion| &mut motion.0.flight0)
            .set_if_neq(packet.flying);
    }
}
