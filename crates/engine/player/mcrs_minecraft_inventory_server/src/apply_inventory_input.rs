use bevy_ecs::change_detection::Mut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::message::Messages;
use bevy_ecs::system::Commands;
use bevy_ecs::world::World;

use mcrs_minecraft_engine_inventory_menu::MenuCommandsExt;
use mcrs_minecraft_engine_item_commit::InventoryRequests;
use mcrs_minecraft_engine_item_commit::RequestResult;
use mcrs_minecraft_engine_item_request::RequestPurpose;
use mcrs_minecraft_engine_slots::Selected;

use crate::InventoryInput;
use crate::MenuViewChange;
use crate::apply_click::apply_click;
use crate::apply_creative_packet::apply_creative_packet;
use mcrs_minecraft_player_holders::HandAction;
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
            InventoryInput::Hand { player, action } => (Ok(()), apply_hand(world, player, action)),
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

fn apply_hand(world: &mut World, player: Entity, action: HandAction) -> Option<MenuViewChange> {
    let results = matches!(action, HandAction::SwapHands).then(|| {
        world
            .get_resource::<Messages<RequestResult>>()
            .map(Messages::get_cursor_current)
    });
    request_action(world, player, InventoryActionKind::Hand(action));
    let mut results = results??;
    world.flush();
    let selected = world.get::<Selected>(player)?.0;
    let source = world.get_resource::<InventoryRequests>()?.source;
    let rejected = results
        .read(world.get_resource::<Messages<RequestResult>>()?)
        .any(|result| {
            result.holder == player
                && result.id.source == source
                && result.id.serial == RequestPurpose::HandSwap.serial()
                && result.outcome.is_err()
        });
    rejected.then_some(MenuViewChange::RejectedSwap { player, selected })
}

fn request_action(world: &mut World, player: Entity, kind: InventoryActionKind) {
    let action = PlayerInventoryAction { player, kind };
    world.write_message(action.clone());
    world.trigger(action);
}
