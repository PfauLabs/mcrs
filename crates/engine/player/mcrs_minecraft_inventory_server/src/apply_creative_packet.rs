use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::InRef;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::MaxStackSize;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;

use crate::ContainerId;
use crate::InventoryInput;
use crate::menu_slots::MenuSlots;
use mcrs_minecraft_inventory_player::CreativeDropLimit;
use mcrs_minecraft_inventory_player::CreativeDrops;
use mcrs_minecraft_player_holders::InventoryActionKind;
use mcrs_minecraft_player_holders::PlayerInventoryAction;

pub(crate) fn apply_creative_packet(
    InRef(input): InRef<InventoryInput>,
    mut players: Query<(&Menus, Option<&PlayerGameMode>, Option<&mut CreativeDrops>)>,
    menus: Query<(&MenuLayout, &MenuParts), With<ContainerId>>,
    table: Res<ItemTable>,
    clock: Res<BirthClock>,
    mut commands: Commands,
) {
    let &InventoryInput::CreativeSet {
        player,
        slot,
        ref stack,
    } = input
    else {
        return;
    };
    let Ok((player_menus, game_mode, drops)) = players.get_mut(player) else {
        return;
    };
    let Some(first) = player_menus.iter().next() else {
        return;
    };
    let Ok((layout, parts)) = menus.get(first) else {
        return;
    };
    let menu = MenuSlots { layout, parts };
    let stack = stack.as_ref();
    let creative = game_mode.is_some_and(|game_mode| game_mode.0 == GameMode::Creative);
    let fits = stack.is_none_or(|stack| {
        let max: Option<MaxStackSize> = Holds::get(&StackWithTable::new(stack, &*table));
        stack.count().get() <= MaxStackSize::capacity(max)
    });
    let entry = u16::try_from(slot)
        .ok()
        .filter(|index| (1..menu.len()).contains(index))
        .and_then(|index| menu.slot(index));
    if creative && fits && slot < 0 {
        let dropped = if let Some(mut drops) = drops {
            drops.try_drop(clock.0, CreativeDropLimit::Server)
        } else {
            let mut drops = CreativeDrops::default();
            let dropped = drops.try_drop(clock.0, CreativeDropLimit::Server);
            commands.entity(player).insert(drops);
            dropped
        };
        if dropped && let Some(stack) = stack {
            request_action(
                commands.reborrow(),
                player,
                InventoryActionKind::CreativeDrop(stack.clone()),
            );
        }
        return;
    }
    if creative
        && fits
        && let Some(target) = entry
    {
        request_action(
            commands.reborrow(),
            player,
            InventoryActionKind::CreativeSet {
                slot: target,
                stack: stack.cloned(),
            },
        );
    }
}

fn request_action(mut commands: Commands, player: Entity, kind: InventoryActionKind) {
    let action = PlayerInventoryAction { player, kind };
    commands.write_message(action.clone());
    commands.trigger(action);
}
