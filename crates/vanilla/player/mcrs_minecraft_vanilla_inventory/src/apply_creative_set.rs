use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item_commit::RequestCommandsExt;
use mcrs_minecraft_engine_item_commit::RequestResult;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_item_request::RequestId;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_player_holders::PlayerHolders;

use mcrs_minecraft_engine_item_commit::InventoryRequests;
use mcrs_minecraft_engine_item_request::RequestPurpose;
use mcrs_minecraft_inventory_transaction::Op;

pub(crate) fn apply_creative_set(
    In((player, slot, stack)): In<(Entity, SlotRef, Option<ItemStack>)>,
    players: Query<Option<&PlayerGameMode>, With<PlayerHolders>>,
    table: Res<ItemTable>,
    requests: Option<Res<InventoryRequests>>,
    commands: Commands,
) {
    let Ok(game_mode) = players.get(player) else {
        return;
    };
    if !is_creative(game_mode) {
        return;
    }
    submit_set(
        player,
        slot,
        stack,
        RequestPurpose::Creative,
        &table,
        requests.as_deref(),
        commands,
    );
}

pub(crate) fn apply_set_slot(
    In((player, slot, stack)): In<(Entity, SlotRef, Option<ItemStack>)>,
    players: Query<(), With<PlayerHolders>>,
    table: Res<ItemTable>,
    requests: Option<Res<InventoryRequests>>,
    commands: Commands,
) {
    if players.get(player).is_err() {
        return;
    }
    submit_set(
        player,
        slot,
        stack,
        RequestPurpose::SetSlot,
        &table,
        requests.as_deref(),
        commands,
    );
}

fn submit_set(
    player: Entity,
    slot: SlotRef,
    stack: Option<ItemStack>,
    purpose: RequestPurpose,
    table: &ItemTable,
    requests: Option<&InventoryRequests>,
    mut commands: Commands,
) {
    let Some(requests) = requests else {
        return;
    };
    if !fits(stack.as_ref(), table) {
        return;
    }
    let count = stack.as_ref().map_or(0, |stack| stack.count().get());
    let spawned = stack.map(|stack| commands.spawn_stack(stack).id());
    let id = RequestId {
        source: requests.source,
        serial: purpose.serial(),
    };
    commands
        .entity(player)
        .request(Request::new(id).with(Op::Set {
            slot,
            stack: spawned,
            count,
        }));
    if let Some(spawned) = spawned {
        commands.queue(move |world: &mut World| despawn_if_rejected(world, player, spawned, id));
    }
}

pub(crate) fn is_creative(game_mode: Option<&PlayerGameMode>) -> bool {
    game_mode.is_some_and(|game_mode| game_mode.0 == GameMode::Creative)
}

pub(crate) fn fits(stack: Option<&ItemStack>, table: &ItemTable) -> bool {
    stack.is_none_or(|stack| {
        stack.count().get() <= StackWithTable::new(stack, table).max_stack_size()
    })
}

pub(crate) fn despawn_if_rejected(world: &mut World, player: Entity, stack: Entity, id: RequestId) {
    let rejected = (world.get_resource::<Messages<RequestResult>>())
        .and_then(|results| {
            results
                .iter_current_update_messages()
                .filter(|result| result.holder == player && result.id == id)
                .last()
        })
        .is_some_and(|result| result.outcome.is_err());
    if rejected {
        world.despawn(stack);
    }
}
