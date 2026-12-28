use bevy_app::{App, FixedPostUpdate, Plugin};
use bevy_ecs::prelude::IntoScheduleConfigs;
use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_player_swing::{PendingPlayerSwings, PlayerSwingPlugin};
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_replication::PlayerData;

use crate::player_signal::publish_player_signals;
use crate::publish_player_tiles::publish_player_tiles;
use crate::replicated::Replicated;

#[derive(Debug, Default)]
pub struct PlayerSwingBroadcastPlugin;

impl Plugin for PlayerSwingBroadcastPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(PlayerSwingBroadcastDimensionPlugin);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PlayerSwingBroadcastDimensionPlugin;

impl Plugin for PlayerSwingBroadcastDimensionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PlayerSwingPlugin);
        app.init_resource::<PendingPlayerSwings>();
        app.add_systems(
            FixedPostUpdate,
            publish_player_swings
                .run_if(has_pending_player_swings)
                .after(publish_player_tiles)
                .before(publish_player_signals),
        );
    }
}

fn has_pending_player_swings(pending: Res<PendingPlayerSwings>) -> bool {
    !pending.is_empty()
}

fn publish_player_swings(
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
                        recipients: swing.recipients(),
                    }
                    .into(),
                ),
            );
        }
    }
}
