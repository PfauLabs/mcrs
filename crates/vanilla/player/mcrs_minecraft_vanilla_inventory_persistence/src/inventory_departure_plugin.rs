use bevy_app::{App, Last, Plugin, Update};
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_engine_player_flow::InboundPlayerDespawnSet;
use mcrs_minecraft_engine_player_flow::RespawnDepartureRequest;
use mcrs_minecraft_engine_shared::InboundPlayerDespawn;

use crate::departure_close::{close_at_dimension_change, close_at_leave, departures_requested};

#[derive(Clone)]
pub(crate) struct InventoryDeparturePlugin;

impl Plugin for InventoryDeparturePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<InboundPlayerDespawn>()
            .add_message::<RespawnDepartureRequest>()
            .add_systems(
                Update,
                close_at_leave
                    .run_if(on_message::<InboundPlayerDespawn>)
                    .in_set(InboundPlayerDespawnSet::Close),
            )
            .add_systems(
                Last,
                close_at_dimension_change
                    .run_if(on_message::<RespawnDepartureRequest>.or_else(departures_requested)),
            );
    }
}
