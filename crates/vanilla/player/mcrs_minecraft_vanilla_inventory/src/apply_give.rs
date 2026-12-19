use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item_commit::InventoryRequests;
use mcrs_minecraft_engine_item_commit::RequestCommandsExt;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_item_request::RequestId;
use mcrs_minecraft_engine_item_request::RequestPurpose;
use mcrs_minecraft_engine_player_flow::GiveRequested;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_inventory_transaction::Op;
use mcrs_minecraft_item_entity::Cause;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_entity::LIFETIME;
use mcrs_minecraft_item_entity::NEVER_PICKED_UP;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_vanilla_item_launch::ItemEntityCommandsExt;
use mcrs_minecraft_vanilla_item_launch::Owner;
use mcrs_minecraft_vanilla_item_launch::hand_launch;

use crate::PlayerInventories;
use crate::apply_creative_set::despawn_if_rejected;
use crate::close_place::slot_place;
use crate::insert_stack::insert_stack;
use crate::insert_stack::max_stack_size;
use crate::launch_drops::eye_height_of;

const DISPLAY: ItemEntity = ItemEntity {
    age: LIFETIME - 1,
    pickup_delay: NEVER_PICKED_UP,
    health: mcrs_minecraft_item_entity::DEFAULT_HEALTH,
};

pub(crate) fn apply_give(
    given: On<GiveRequested>,
    table: Option<Res<ItemTable>>,
    mut commands: Commands,
) {
    let Some(table) = table else {
        return;
    };
    let stack = ItemStack::normalize(given.item.clone(), &*table);
    let template = commands.spawn_stack(stack.clone()).id();
    commands.run_system_cached_with(
        insert_given,
        Given {
            player: given.player,
            stack,
            template,
            count: given.count,
        },
    );
}

struct Given {
    player: Entity,
    stack: ItemStack,
    template: Entity,
    count: u16,
}

fn insert_given(
    In(given): In<Given>,
    world: &World,
    table: Option<Res<ItemTable>>,
    requests: Option<Res<InventoryRequests>>,
    mut inventories: PlayerInventories,
    held: Query<&Slots>,
    players: Query<
        (
            Option<&Transform>,
            Option<&Pose>,
            Option<&AttributeInstances>,
            Option<&GameProfile>,
        ),
        With<PlayerHolders>,
    >,
    mut commands: Commands,
) {
    let Given {
        player,
        stack,
        template,
        count,
    } = given;
    commands.entity(template).despawn();
    let (Some(table), Some(requests)) = (table, requests) else {
        return;
    };
    let (Some(items), Ok(held), Ok((transform, pose, attributes, profile))) = (
        inventories.capture(player),
        held.get(player),
        players.get(player),
    ) else {
        return;
    };
    let size = u16::from(max_stack_size(&stack, &table)).max(1);
    let transform = transform.copied().unwrap_or(Transform::IDENTITY);
    let eye_height = eye_height_of(pose, attributes);
    let source = profile.map_or(0, |profile| profile.id.as_u128());
    let mut after = items.slots.clone();
    let mut rest = count;
    while rest > 0 {
        let part = rest.min(size);
        rest -= part;
        let Some(count) = u8::try_from(part).ok().and_then(Count::new) else {
            break;
        };
        let mut piece = stack.clone();
        piece.set_count(count);
        let mut moves = Vec::new();
        let left = insert_stack(
            &after,
            items.selected,
            &piece,
            &table,
            |index| slot_place(world, player, template, index),
            |index, moved| moves.push((index, moved)),
        );
        for (index, moved) in moves {
            add(&mut after, index, &piece, moved);
        }
        let mut launch = hand_launch(transform, eye_height, source, Cause::GiveRest);
        match Count::new(left) {
            None => {
                piece.set_count(Count::ONE);
                launch.values = DISPLAY;
                commands.spawn_stack(piece).launch(launch);
            }
            Some(left) => {
                piece.set_count(left);
                launch.owner = profile.map(|profile| Owner(profile.id.as_u128()));
                commands.spawn_stack(piece).launch(launch);
            }
        }
    }
    let id = RequestId {
        source: requests.source,
        serial: RequestPurpose::Give.serial(),
    };
    let mut request = Request::new(id);
    let mut spawned = Vec::new();
    let mut changed = false;
    for (index, (before, now)) in items.slots.iter().zip(&after).enumerate() {
        let (Some(now), Ok(slot)) = (now, u16::try_from(index)) else {
            continue;
        };
        if before.as_ref().map(ItemStack::count) == Some(now.count()) {
            continue;
        }
        let entity = held.get(index).unwrap_or_else(|| {
            let entity = commands.spawn_stack(now.clone()).id();
            spawned.push(entity);
            entity
        });
        changed = true;
        request = request.with(Op::Set {
            slot: SlotRef {
                holder: player,
                index: slot,
            },
            stack: Some(entity),
            count: now.count().get(),
        });
    }
    if !changed {
        return;
    }
    commands.entity(player).request(request);
    for stack in spawned {
        commands.queue(move |world: &mut World| despawn_if_rejected(world, player, stack, id));
    }
}

fn add(slots: &mut [Option<ItemStack>], index: u16, piece: &ItemStack, moved: u8) {
    let Some(slot) = slots.get_mut(usize::from(index)) else {
        return;
    };
    let total = slot
        .as_ref()
        .map_or(0, |held| held.count().get())
        .saturating_add(moved);
    let Some(total) = Count::new(total) else {
        return;
    };
    let mut stack = slot.take().unwrap_or_else(|| piece.clone());
    stack.set_count(total);
    *slot = Some(stack);
}
