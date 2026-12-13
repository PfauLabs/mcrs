use bevy::prelude::*;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundGameEvent, ClientboundPlayerAbilities,
};
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;

use crate::local_motion::{Flight, LocalMotion, flight_after_change};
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
        let flying = flight_after_change(
            mode,
            if motion.0.flight0 {
                Flight::Flying
            } else {
                Flight::Grounded
            },
        );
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
