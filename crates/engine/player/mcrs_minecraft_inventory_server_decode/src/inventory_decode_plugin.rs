use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_inventory_server::InventoryInput;

use crate::close_container::close_container;
use crate::decode_click::decode_click;
use crate::decode_hand_action::decode_hand_action;
use crate::set_carried_item::set_carried_item;
use crate::set_creative_mode_slot::set_creative_mode_slot;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventoryDecodePlugin;

impl Plugin for InventoryDecodePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<InventoryInput>()
            .add_observer(set_carried_item)
            .add_observer(decode_click)
            .add_observer(decode_hand_action)
            .add_observer(close_container)
            .add_observer(set_creative_mode_slot);
    }
}
