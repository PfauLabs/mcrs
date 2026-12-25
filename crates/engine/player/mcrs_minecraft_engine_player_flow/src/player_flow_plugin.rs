use crate::client_view_distance::follow_client_view_distance;
use crate::consume_inbound_player_spawn::{InboundPlayerSpawnSet, consume_inbound_player_spawn};
use crate::departure::PlayerTransfer;
use crate::enter_level_packets::{EnterLevel, EnterLevelSet, enter_levels};
use crate::op_level::{refresh_op_levels, send_op_level};
use crate::persistence;
use crate::player_dimension_change::receive_transfers;
use crate::player_order::{OrderedPlayer, obey_orders};
use bevy_app::{App, FixedPreUpdate, FixedUpdate, Plugin, Update};
use bevy_ecs::query::Changed;
use bevy_ecs::schedule::common_conditions::{
    any_match_filter, on_message, resource_exists, resource_exists_and_changed,
};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use mcrs_minecraft_engine_columns::SaveRequest;
use mcrs_minecraft_engine_entity::ChangeDimensionRequest;
use mcrs_minecraft_engine_player_state::ClientInfo;
use mcrs_minecraft_engine_session::DimPlayerIndex;
use mcrs_minecraft_engine_shared::{
    AnnounceOpLevel, DefaultGameMode, DimInboxDrain, InboundPlayerSpawn, OpList,
    OutboundPlayerLeft, OutboundPlayerReleased, PlayerEnteredWorld,
};
use mcrs_minecraft_engine_tick::TickSet;

pub struct PlayerFlowPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InboundPlayerDespawnSet {
    Drop,
    Close,
}

impl Plugin for PlayerFlowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DefaultGameMode>();
        app.init_resource::<persistence::PlayerSaveQueue>();
        app.init_resource::<DimPlayerIndex>();
        app.add_message::<ChangeDimensionRequest>();
        app.add_message::<PlayerTransfer>();
        app.add_message::<EnterLevel>();
        app.add_message::<PlayerEnteredWorld>();
        app.add_message::<OrderedPlayer>();
        app.add_message::<OutboundPlayerLeft>();
        app.add_message::<OutboundPlayerReleased>();
        app.add_systems(
            FixedUpdate,
            follow_client_view_distance
                .run_if(any_match_filter::<Changed<ClientInfo>>)
                .in_set(TickSet::ClientInput),
        );
        app.add_systems(
            Update,
            (
                consume_inbound_player_spawn
                    .run_if(on_message::<InboundPlayerSpawn>)
                    .in_set(InboundPlayerSpawnSet),
                refresh_op_levels.run_if(resource_exists_and_changed::<OpList>),
                send_op_level,
            )
                .chain()
                .in_set(AnnounceOpLevel),
        );
        app.configure_sets(
            Update,
            (
                InboundPlayerDespawnSet::Drop,
                InboundPlayerDespawnSet::Close,
            )
                .chain()
                .after(InboundPlayerSpawnSet),
        );
        app.add_systems(
            FixedPreUpdate,
            (
                receive_transfers.run_if(on_message::<PlayerTransfer>),
                enter_levels.run_if(on_message::<EnterLevel>),
            )
                .chain()
                .in_set(DimInboxDrain::After),
        );
        app.add_systems(
            FixedPreUpdate,
            obey_orders
                .run_if(on_message::<OrderedPlayer>)
                .in_set(DimInboxDrain::After)
                .after(enter_levels),
        );
        app.add_systems(
            FixedUpdate,
            enter_levels
                .run_if(on_message::<EnterLevel>)
                .in_set(EnterLevelSet),
        );
        app.add_systems(
            FixedUpdate,
            (
                persistence::autosave_players.run_if(resource_exists::<SaveRequest>),
                persistence::finish_player_saves.run_if(persistence::player_saves_pending),
            )
                .chain()
                .in_set(TickSet::Output),
        );
    }
}
