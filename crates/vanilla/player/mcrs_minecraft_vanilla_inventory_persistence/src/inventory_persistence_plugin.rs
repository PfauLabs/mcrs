use bevy_app::{App, Last, Plugin, Update};
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_engine_entity::ChangeDimensionRequest;
use mcrs_minecraft_engine_player_flow::InboundPlayerDespawnSet;
use mcrs_minecraft_engine_shared::{InboundPlayerDespawn, PersistScope, PersistedAppExt};

use crate::carried_codec::{CARRIED_KEYS, apply_carried, capture_carried};
use crate::departure_close::{close_at_dimension_change, close_at_leave, departures_requested};
use crate::item_file_codec::register_ender_items;
use crate::player_file_codec::{apply_player_file, capture_player_file};
use mcrs_minecraft_inventory_file::FILE_KEYS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventoryPersistencePlugin;

impl Plugin for InventoryPersistencePlugin {
    fn build(&self, app: &mut App) {
        register_ender_items(app);
        app.register_persisted_codec(
            &FILE_KEYS,
            PersistScope::Persisted,
            capture_player_file,
            apply_player_file,
        )
        .register_persisted_codec(
            CARRIED_KEYS,
            PersistScope::TravelOnly,
            capture_carried,
            apply_carried,
        )
        .add_message::<InboundPlayerDespawn>()
        .add_message::<ChangeDimensionRequest>()
        .add_systems(
            Update,
            close_at_leave
                .run_if(on_message::<InboundPlayerDespawn>)
                .in_set(InboundPlayerDespawnSet::Close),
        )
        .add_systems(
            Last,
            close_at_dimension_change
                .run_if(on_message::<ChangeDimensionRequest>.or_else(departures_requested)),
        );
    }
}
