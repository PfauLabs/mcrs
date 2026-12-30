use bevy::prelude::*;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundGameEvent, ClientboundPlayerAbilities,
};
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;

use crate::local_motion::LocalMotion;
use mcrs_minecraft_client_session::LocalPlayer;

#[must_use]
pub(crate) fn received(abilities: Abilities, packet: ClientboundPlayerAbilities) -> Abilities {
    Abilities {
        invulnerable: packet.invulnerable,
        may_fly: packet.may_fly,
        instant_build: packet.instant_build,
        ..abilities
    }
}

pub(crate) fn on_game_event(
    event: On<Received<ClientboundGameEvent>>,
    mut abilities: Query<&mut Abilities, With<LocalPlayer>>,
    mut motion: Query<&mut LocalMotion, With<LocalPlayer>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let GameEventKind::ChangeGameMode(mode) = packet.game_event else {
        return;
    };
    if let Ok(mut abilities) = abilities.single_mut() {
        abilities.set_if_neq(Abilities::new(mode));
    }
    if let Ok(motion) = motion.single_mut() {
        let flying = mode.flying_after_change(motion.flight0);
        motion
            .map_unchanged(|motion| &mut motion.flight0)
            .set_if_neq(flying);
    }
}

pub(crate) fn on_player_abilities(
    event: On<Received<ClientboundPlayerAbilities>>,
    mut abilities: Query<(&mut Abilities, &mut AbilitySpeeds), With<LocalPlayer>>,
    mut motion: Query<&mut LocalMotion, With<LocalPlayer>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if let Ok((mut abilities, mut speeds)) = abilities.single_mut() {
        let next = received(*abilities, packet);
        abilities.set_if_neq(next);
        speeds.set_if_neq(AbilitySpeeds {
            flying: packet.flying_speed,
            walking: packet.walking_speed,
        });
    }
    if let Ok(motion) = motion.single_mut() {
        motion
            .map_unchanged(|motion| &mut motion.flight0)
            .set_if_neq(packet.flying);
    }
}
