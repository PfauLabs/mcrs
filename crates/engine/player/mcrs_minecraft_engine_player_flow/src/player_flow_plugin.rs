use crate::client_view_distance::on_client_view_distance;
use crate::consume_inbound_player_spawn::{InboundPlayerSpawnSet, consume_inbound_player_spawn};
use crate::departure::PlayerTransfer;
use crate::op_level::{refresh_op_levels, send_op_level};
use crate::persistence;
use crate::player_dimension_change::receive_transfers;
use crate::player_order::{OrderedPlayer, obey_orders};
use bevy_app::{App, FixedPreUpdate, FixedUpdate, Plugin, Update};
use bevy_ecs::schedule::common_conditions::{
    on_message, resource_exists, resource_exists_and_changed,
};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use mcrs_minecraft_engine_columns::SaveRequest;
use mcrs_minecraft_engine_entity::ChangeDimensionRequest;
use mcrs_minecraft_engine_session::DimPlayerIndex;
use mcrs_minecraft_engine_shared::{
    AnnounceOpLevel, AnswerOpLevel, DefaultGameMode, DimInboxDrain, InboundPlayerSpawn,
    OpLevelAnnounced, OpList, OutboundPlayerReleased,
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
        if !app.is_plugin_added::<persistence::PlayerPersistencePlugin>() {
            app.add_plugins(persistence::PlayerPersistencePlugin);
        }
        app.init_resource::<persistence::PlayerSaveQueue>();
        app.init_resource::<DimPlayerIndex>();
        app.add_message::<ChangeDimensionRequest>();
        app.add_message::<PlayerTransfer>();
        app.add_message::<OpLevelAnnounced>();
        app.add_message::<OrderedPlayer>();
        app.add_message::<OutboundPlayerReleased>();
        app.configure_sets(Update, (AnnounceOpLevel, AnswerOpLevel).chain());
        app.add_observer(on_client_view_distance);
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
            receive_transfers
                .run_if(on_message::<PlayerTransfer>)
                .in_set(DimInboxDrain::After),
        );
        app.add_systems(
            FixedPreUpdate,
            obey_orders
                .run_if(on_message::<OrderedPlayer>)
                .in_set(DimInboxDrain::After)
                .after(receive_transfers),
        );
        app.add_systems(
            FixedUpdate,
            (
                persistence::autosave_players.run_if(resource_exists::<SaveRequest>),
                persistence::finish_player_saves.run_if(persistence::player_saves_pending),
            )
                .chain()
                .in_set(TickSet::Output)
                .in_set(PlayerAutosaveSet),
        );
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayerAutosaveSet;
