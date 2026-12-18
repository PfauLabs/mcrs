use bevy::prelude::*;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRespawn, ClientboundSetExperience,
};

use mcrs_minecraft_client_session::Player;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerExperience {
    pub progress: f32,
    pub level: i32,
    pub total: i32,
}

pub(crate) fn on_set_experience(
    event: On<Received<ClientboundSetExperience>>,
    mut player: Query<&mut PlayerExperience, With<Player>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok(mut experience) = player.single_mut() else {
        return;
    };
    let progress = if packet.experience_progress.is_finite() {
        packet.experience_progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    experience.set_if_neq(PlayerExperience {
        progress,
        level: packet.experience_level.0.max(0),
        total: packet.total_experience.0.max(0),
    });
}

pub(crate) fn on_respawn(
    event: On<Received<ClientboundRespawn>>,
    mut player: Query<&mut PlayerExperience, With<Player>>,
) {
    if event
        .packet()
        .is_some_and(|packet| packet.data_to_keep & ClientboundRespawn::KEEP_ENTITY_DATA == 0)
        && let Ok(mut experience) = player.single_mut()
    {
        experience.set_if_neq(PlayerExperience::default());
    }
}
