use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::common_conditions::on_message;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_inventory_menu::MenuPlugin;
use mcrs_minecraft_engine_item_commit::InventorySet;
use mcrs_minecraft_engine_slots::SlotChanged;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_inventory_server::InventoryInput;
use mcrs_minecraft_player_holders::HeldSlotResend;

use crate::apply_view_change::apply_view_change;
use crate::close_menu_sync::close_menu_sync;
use crate::open_menu_sync::open_menu_sync;
use crate::send_full_state::{FullSends, any_full_send, send_full_state};
use crate::sent_selected::SentSelected;
use crate::sync_held_slot::{note_client_selection, resend_held_slot, sync_held_slot};
use crate::sync_menus::sync_menus;
use crate::sync_work::SyncWork;
use crate::wear_inventory::{selection_changed, wear_inventory};

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InventoryServerSet {
    Sync,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventorySyncPlugin;

impl Plugin for InventorySyncPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MenuPlugin>() {
            app.add_plugins(MenuPlugin);
        }
        app.add_message::<OutboundPlayerPacket>()
            .add_message::<HeldSlotResend>()
            .add_message::<InventoryInput>()
            .add_message::<SlotChanged>()
            .add_message::<SyncWork>()
            .init_resource::<FullSends>()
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
                    note_client_selection.run_if(on_message::<InventoryInput>),
                    send_full_state.run_if(any_full_send),
                    resend_held_slot.run_if(on_message::<HeldSlotResend>),
                    sync_held_slot.run_if(any_with_component::<SentSelected>),
                    sync_menus.run_if(on_message::<SyncWork>.or_eager(on_message::<SlotChanged>)),
                )
                    .chain()
                    .in_set(InventoryServerSet::Sync),
            )
            .add_systems(
                FixedUpdate,
                wear_inventory
                    .run_if(on_message::<SlotChanged>.or_eager(selection_changed))
                    .in_set(InventoryServerSet::Sync),
            )
            .add_observer(open_menu_sync)
            .add_observer(close_menu_sync)
            .add_observer(apply_view_change);
    }
}
