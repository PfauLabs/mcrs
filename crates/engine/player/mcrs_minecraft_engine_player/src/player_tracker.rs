use bevy_app::{App, FixedPostUpdate, FixedPreUpdate, Last, Plugin};
use bevy_ecs::prelude::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{any_match_filter, any_with_component, on_message};
use bevy_ecs::system::{ParamBuilder, SystemParamBuilder};
use mcrs_minecraft_engine_block_update::VoxelUpdateSet;
use mcrs_minecraft_engine_entity::Player;

use crate::player_entries::PlayerEntries;
use crate::player_listing::{
    note_added_player, note_changed_reasons, report_tab_players, tab_players_changed,
};
use crate::player_respawned::{PlayerRespawned, publish_player_respawns};
use crate::player_signal::{PlayerSignal, publish_player_signals};
use crate::publish_player_spawns::{
    UnreplicatedPlayer, publish_first_state, publish_player_spawns,
};
use crate::publish_player_tiles::{
    PublishPlayerTiles, publish_player_despawn, publish_player_tiles,
};
use mcrs_minecraft_engine_entity_data::EntryTable;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_engine_tab_list::{OutboundTabPlayer, TabTreePlugin};

pub struct PlayerTrackerPlugin;

impl Plugin for PlayerTrackerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<mcrs_minecraft_engine_session::DimPlayerIndex>();
        app.init_resource::<TileEvents>();
        app.init_resource::<EntryTable>();
        app.add_plugins(TabTreePlugin);
        app.add_message::<OutboundTabPlayer>();
        app.add_message::<PlayerSignal>();
        app.add_message::<PlayerRespawned>();
        app.add_observer(publish_player_despawn);
        app.add_observer(publish_first_state);
        app.add_observer(note_added_player);
        app.add_observer(note_changed_reasons);
        app.add_systems(Last, report_tab_players.run_if(tab_players_changed));
        app.add_systems(
            FixedPreUpdate,
            crate::drain_player_despawn::drain_inbound_player_despawn
                .run_if(on_message::<mcrs_minecraft_engine_shared::InboundPlayerDespawn>)
                .after(mcrs_minecraft_engine_player_flow::PlayerOrderSet),
        );
        app.add_systems(
            FixedPostUpdate,
            (
                publish_player_tiles
                    .run_if(any_with_component::<Player>)
                    .after(VoxelUpdateSet::NetworkSync),
                (
                    ParamBuilder,
                    ParamBuilder,
                    PlayerEntries::builder(),
                    ParamBuilder,
                    ParamBuilder,
                )
                    .build_system(publish_player_spawns)
                    .run_if(any_match_filter::<UnreplicatedPlayer>)
                    .before(publish_player_tiles),
            )
                .in_set(PublishPlayerTiles),
        );
        app.add_systems(
            FixedPostUpdate,
            (
                publish_player_signals
                    .run_if(on_message::<PlayerSignal>)
                    .after(PublishPlayerTiles),
                publish_player_respawns
                    .run_if(on_message::<PlayerRespawned>)
                    .after(publish_player_signals),
            ),
        );
    }
}
