use bevy_ecs::change_detection::Mut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::message::Messages;
use bevy_ecs::system::Commands;
use bevy_ecs::world::World;

use mcrs_minecraft_engine_inventory_menu::MenuCommandsExt;

use crate::InventoryInput;
use crate::MenuViewChange;
use crate::apply_click::apply_click;
use crate::apply_creative_packet::apply_creative_packet;
use mcrs_minecraft_player_holders::InventoryActionKind;
use mcrs_minecraft_player_holders::PlayerInventoryAction;

pub(crate) fn apply_inventory_input(
    mut inputs: MessageReader<InventoryInput>,
    mut commands: Commands,
) {
    for (_, id) in inputs.read_with_id() {
        let id = id.id;
        commands.queue(move |world: &mut World| apply_input(world, id));
    }
}

fn apply_input(world: &mut World, id: usize) {
    let change = world.try_resource_scope(|world, inputs: Mut<Messages<InventoryInput>>| {
        let (input, id) = inputs.get_message(id)?;
        let (applied, change) = match *input {
            InventoryInput::Click { .. } => match apply_click(world, input, id) {
                Ok(change) => (Ok(()), change),
                Err(error) => {
                    tracing::warn!(%error, "an inventory input did not apply");
                    (Ok(()), None)
                }
            },
            InventoryInput::CreativeSet { player, .. } => (
                world.run_system_cached_with(apply_creative_packet, input),
                Some(MenuViewChange::CreativeSet { player, input: id }),
            ),
            InventoryInput::Close { player } => {
                world.commands().entity(player).close_menu_from_viewer();
                (Ok(()), None)
            }
            InventoryInput::Hand { player, action } => {
                request_action(world, player, InventoryActionKind::Hand(action));
                (Ok(()), None)
            }
            InventoryInput::SelectSlot { player, slot } => {
                if let Ok(slot) = u8::try_from(slot) {
                    request_action(world, player, InventoryActionKind::SelectSlot(slot));
                }
                (Ok(()), None)
            }
        };
        if let Err(error) = applied {
            tracing::warn!(%error, "an inventory input did not apply");
        }
        change
    });
    if let Some(Some(change)) = change {
        world.trigger(change);
    }
    world.flush();
}

fn request_action(world: &mut World, player: Entity, kind: InventoryActionKind) {
    let action = PlayerInventoryAction { player, kind };
    world.write_message(action.clone());
    world.trigger(action);
}
