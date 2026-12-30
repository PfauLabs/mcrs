use crate::client_view_distance::{ViewDistanceInputChanged, derive_view_distances};
use crate::consume_inbound_player_spawn::{InboundPlayerSpawnSet, consume_inbound_player_spawn};
use crate::departure::PlayerTransfer;
use crate::enter_level_packets::{EnterLevelSet, enter_levels};
use crate::op_level::{refresh_op_levels, send_op_level};
use crate::persistence;
use crate::player_dimension_change::receive_transfers;
use crate::player_order::{OrderedPlayer, PlayerOrderSet, obey_orders};
use crate::revived_file_state::reset_file_state;
use bevy_app::{App, FixedPreUpdate, FixedUpdate, Plugin, Update};
use bevy_ecs::schedule::common_conditions::{
    any_component_removed, any_match_filter, on_message, resource_exists,
    resource_exists_and_changed,
};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition, SystemSet};
use mcrs_minecraft_core::MaxViewDistance;
use mcrs_minecraft_engine_columns::SaveRequest;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_player_state::{DepartureRequests, EnterLevel, PlayerMotionSet};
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
        app.init_resource::<GameRules>();
        app.init_resource::<DepartureRequests>();
        app.init_resource::<DefaultGameMode>();
        app.init_resource::<persistence::PlayerSaveQueue>();
        app.init_resource::<DimPlayerIndex>();
        app.add_message::<PlayerTransfer>();
        app.add_message::<EnterLevel>();
        app.add_message::<PlayerEnteredWorld>();
        app.add_message::<OrderedPlayer>();
        app.add_message::<OutboundPlayerLeft>();
        app.add_message::<OutboundPlayerReleased>();
        app.add_observer(reset_file_state);
        app.add_systems(
            FixedUpdate,
            derive_view_distances
                .run_if(
                    any_match_filter::<ViewDistanceInputChanged>
                        .or_else(any_component_removed::<MaxViewDistance>),
                )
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
                receive_transfers
                    .run_if(on_message::<PlayerTransfer>)
                    .in_set(InboundPlayerSpawnSet),
                enter_levels
                    .run_if(on_message::<EnterLevel>)
                    .in_set(EnterLevelSet),
            )
                .chain()
                .in_set(DimInboxDrain::After),
        );
        app.configure_sets(
            FixedPreUpdate,
            PlayerOrderSet.after(PlayerMotionSet::OrderRequests),
        );
        app.add_systems(
            FixedPreUpdate,
            obey_orders
                .run_if(on_message::<OrderedPlayer>)
                .in_set(PlayerOrderSet),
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
