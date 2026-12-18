use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use mcrs_minecraft_player_holders::InventoryActionKind;
use mcrs_minecraft_player_holders::PlayerInventoryAction;

use crate::PlayerInventoryCommandsExt;

pub(crate) fn apply_inventory_action(action: On<PlayerInventoryAction>, mut commands: Commands) {
    let mut player = commands.entity(action.player);
    match &action.kind {
        InventoryActionKind::Hand(hand) => {
            player.hand_action(*hand);
        }
        InventoryActionKind::SelectSlot(slot) => {
            player.select_slot(*slot);
        }
        InventoryActionKind::CreativeSet { slot, stack } => {
            player.creative_set(*slot, stack.clone());
        }
        InventoryActionKind::CreativeDrop(stack) => {
            player.creative_drop(stack.clone());
        }
        InventoryActionKind::PickItem(stack) => {
            player.pick_item(stack.clone());
        }
        _ => {}
    }
}
