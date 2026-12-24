use bevy_app::{App, FixedPostUpdate, FixedPreUpdate, Last, Plugin};
use bevy_ecs::prelude::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_block_update::VoxelUpdateSet;

use crate::player_listing::{
    note_added_player, note_changed_reasons, report_tab_players, tab_players_changed,
};
use crate::player_respawned::{PlayerRespawned, publish_player_respawns};
use crate::player_signal::{PlayerSignal, publish_player_signals};
use crate::publish_player_tiles::{publish_player_despawn, publish_player_tiles};
use crate::replicated::Replicated;
use mcrs_minecraft_engine_player_swing::PendingPlayerSwings;
use mcrs_minecraft_engine_shared::{PlayerTiles, TileEvents};
use mcrs_minecraft_engine_tab_list::{OutboundTabPlayer, TabTreePlugin};
use mcrs_minecraft_replication::PlayerData;

pub struct PlayerTrackerPlugin;

impl Plugin for PlayerTrackerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<mcrs_minecraft_engine_session::DimPlayerIndex>();
        app.init_resource::<TileEvents>();
        app.init_resource::<PendingPlayerSwings>();
        app.add_plugins(TabTreePlugin);
        app.add_message::<OutboundTabPlayer>();
        app.add_message::<PlayerSignal>();
        app.add_message::<PlayerRespawned>();
        app.add_observer(publish_player_despawn);
        app.add_observer(note_added_player);
        app.add_observer(note_changed_reasons);
        app.add_systems(Last, report_tab_players.run_if(tab_players_changed));
        app.add_systems(
            FixedPreUpdate,
            crate::drain_player_despawn::drain_inbound_player_despawn
                .run_if(on_message::<mcrs_minecraft_engine_shared::InboundPlayerDespawn>)
                .after(mcrs_minecraft_engine_shared::DimInboxDrain::After),
        );
        app.add_systems(
            FixedPostUpdate,
            (
                publish_player_tiles.after(VoxelUpdateSet::NetworkSync),
                publish_player_swings
                    .run_if(has_pending_player_swings)
                    .after(publish_player_tiles),
                publish_player_signals
                    .run_if(on_message::<PlayerSignal>)
                    .after(publish_player_swings),
                publish_player_respawns
                    .run_if(on_message::<PlayerRespawned>)
                    .after(publish_player_signals),
            )
                .in_set(PlayerTiles),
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
