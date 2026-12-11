use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_player_swing::PendingPlayerSwings;
use mcrs_minecraft_engine_shared::{Replicated, TileEvents};
use mcrs_minecraft_replication::PlayerData;

pub(crate) fn has_pending_player_swings(pending: Res<PendingPlayerSwings>) -> bool {
    !pending.is_empty()
}

pub(crate) fn publish_player_swings(
    mut pending: ResMut<PendingPlayerSwings>,
    players: Query<&Replicated>,
    mut events: ResMut<TileEvents>,
) {
    for swing in pending.drain() {
        if let Ok(replicated) = players.get(swing.player) {
            events.push(
                replicated.tile,
                replicated.id,
                EntityEvent::Data(
                    PlayerData::Swing {
                        hand: swing.hand,
                        animation: swing.animation,
                        duration: swing.duration,
                        recipients: swing.recipients,
                    }
                    .into(),
                ),
            );
        }
    }
}
