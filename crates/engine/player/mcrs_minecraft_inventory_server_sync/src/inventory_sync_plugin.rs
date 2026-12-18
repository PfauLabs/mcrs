use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::common_conditions::on_message;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_item_commit::InventorySet;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_inventory_server::MenuQueue;
use mcrs_minecraft_inventory_server::MenuSync;
use mcrs_minecraft_inventory_server::SentSelected;
use mcrs_minecraft_player_holders::HeldSlotResend;

use crate::close_menu_sync::close_menu_sync;
use crate::open_menu_sync::open_menu_sync;
use crate::send_full_state::{FullSends, any_full_send, send_full_state};
use crate::sync_held_slot::{resend_held_slot, sync_held_slot};
use crate::sync_menus::sync_menus;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InventoryServerSet {
    Sync,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventorySyncPlugin;

impl Plugin for InventorySyncPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<OutboundPlayerPacket>()
            .add_message::<HeldSlotResend>()
            .init_resource::<FullSends>()
            .init_resource::<MenuQueue>()
            .configure_sets(
                FixedUpdate,
                InventoryServerSet::Sync
                    .after(TickSet::Project)
                    .after(InventorySet::Drops)
                    .before(TickSet::Output),
            )
            .add_systems(
                FixedUpdate,
                (
                    send_full_state.run_if(any_full_send),
                    resend_held_slot.run_if(on_message::<HeldSlotResend>),
                    sync_held_slot.run_if(any_with_component::<SentSelected>),
                    sync_menus.run_if(any_with_component::<MenuSync>),
                )
                    .chain()
                    .in_set(InventoryServerSet::Sync),
            )
            .add_observer(open_menu_sync)
            .add_observer(close_menu_sync);
    }
}
