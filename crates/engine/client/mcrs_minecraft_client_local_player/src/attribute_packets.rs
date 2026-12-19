use bevy::prelude::*;
use mcrs_minecraft_engine_mob_attributes::{AttributeEdit, AttributeEditKind};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_attribute::ReceivedInstance;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundLogin, ClientboundRespawn, ClientboundUpdateAttributes,
};

use mcrs_minecraft_client_player::Sprint;
use mcrs_minecraft_client_session::{JoinedGame, Player};

pub(crate) fn on_login(
    _event: On<Received<ClientboundLogin>>,
    mut player: Query<(Entity, Option<&mut Sprint>), With<Player>>,
    mut edits: MessageWriter<AttributeEdit>,
) {
    let Ok((player, sprint)) = player.single_mut() else {
        return;
    };
    if let Some(mut sprint) = sprint {
        sprint.set_if_neq(Sprint::default());
    }
    edits.write(AttributeEdit {
        target: player,
        kind: AttributeEditKind::Reset,
    });
}

pub(crate) fn on_respawn(
    event: On<Received<ClientboundRespawn>>,
    mut player: Query<(Entity, Option<&mut Sprint>), With<Player>>,
    mut edits: MessageWriter<AttributeEdit>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok((player, sprint)) = player.single_mut() else {
        return;
    };
    if let Some(mut sprint) = sprint {
        sprint.set_if_neq(Sprint::default());
    }
    if packet.data_to_keep & ClientboundRespawn::KEEP_ATTRIBUTE_MODIFIERS == 0 {
        edits.write(AttributeEdit {
            target: player,
            kind: AttributeEditKind::ClearModifiers,
        });
    }
}

pub(crate) fn on_update_attributes(
    event: On<Received<ClientboundUpdateAttributes<'static>>>,
    connections: Query<&JoinedGame>,
    player: Query<Entity, With<Player>>,
    mut edits: MessageWriter<AttributeEdit>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let own = connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == packet.entity_id.0);
    if !own {
        return;
    }
    let Ok(player) = player.single() else {
        return;
    };
    for entry in &packet.attributes {
        match ReceivedInstance::of(entry) {
            Ok(received) => {
                edits.write(AttributeEdit {
                    target: player,
                    kind: AttributeEditKind::Replace(received),
                });
            }
            Err(error) => {
                warn!(%error, "the server sent an attribute entry that the client skips");
            }
        }
    }
}
