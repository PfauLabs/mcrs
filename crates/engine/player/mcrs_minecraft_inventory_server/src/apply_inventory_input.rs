use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageId;
use bevy_ecs::message::Messages;
use bevy_ecs::system::Command;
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

#[derive(Clone, Debug)]
pub struct ApplyInventoryInput(pub InventoryInput);

impl Command for ApplyInventoryInput {
    type Out = ();

    fn apply(self, world: &mut World) {
        if let Some(id) = world.write_message(self.0.clone()) {
            apply_input(world, &self.0, id);
        }
    }
}

fn apply_input(world: &mut World, input: &InventoryInput, id: MessageId<InventoryInput>) {
    let change = match *input {
        InventoryInput::Click { .. } => apply_click(world, input, id).unwrap_or_else(|error| {
            tracing::warn!(%error, "an inventory input did not apply");
            None
        }),
        InventoryInput::CreativeSet { player, .. } => {
            if let Err(error) = world.run_system_cached_with(apply_creative_packet, input) {
                tracing::warn!(%error, "an inventory input did not apply");
            }
            Some(MenuViewChange::CreativeSet { player, input: id })
        }
        InventoryInput::Close { player } => {
            world.commands().entity(player).close_menu_from_viewer();
            None
        }
        InventoryInput::Hand { player, action } => apply_hand(world, player, action),
        InventoryInput::SelectSlot { player, slot } => {
            if let Ok(slot) = u8::try_from(slot) {
                PlayerInventoryAction {
                    player,
                    kind: InventoryActionKind::SelectSlot(slot),
                }
                .request(world.commands());
            }
            None
        }
    };
    if let Some(change) = change {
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
    PlayerInventoryAction {
        player,
        kind: InventoryActionKind::Hand(action),
    }
    .request(world.commands());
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
