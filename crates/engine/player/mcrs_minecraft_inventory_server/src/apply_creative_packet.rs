use bevy_ecs::entity::Entity;
use bevy_ecs::system::Commands;
use bevy_ecs::system::InRef;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_inventory_client_view::SlotView;
use mcrs_minecraft_inventory_client_view::ViewSlot;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::MaxStackSize;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::StackView;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_table::ItemTable;

use crate::InventoryInput;
use crate::MenuSync;
use crate::creative_drops::CreativeDrops;
use crate::menu_slots::MenuSlots;
use mcrs_minecraft_player_holders::InventoryActionKind;
use mcrs_minecraft_player_holders::PlayerInventoryAction;

pub(crate) fn apply_creative_packet(
    InRef(input): InRef<InventoryInput>,
    mut players: Query<(&Menus, Option<&PlayerGameMode>, &mut CreativeDrops)>,
    mut menus: Query<(&MenuLayout, &MenuParts, &mut MenuSync)>,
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
    let Ok((player_menus, game_mode, mut drops)) = players.get_mut(player) else {
        return;
    };
    let Some(first) = player_menus.iter().next() else {
        return;
    };
    let Ok((layout, parts, mut sync)) = menus.get_mut(first) else {
        return;
    };
    let menu = MenuSlots { layout, parts };
    let stack = stack.as_ref();
    let creative = game_mode.is_some_and(|game_mode| game_mode.0 == GameMode::Creative);
    let fits = stack.is_none_or(|stack| {
        stack.count().get()
            <= Count::capacity(StackWithTable::new(stack, &*table).get::<MaxStackSize>())
    });
    let entry = u16::try_from(slot)
        .ok()
        .filter(|index| (1..menu.len()).contains(index))
        .and_then(|index| menu.slot(index));
    if creative && fits && slot < 0 {
        if drops.try_drop(clock.0)
            && let Some(stack) = stack
        {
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
    set_view(&mut sync, slot, stack);
}

fn request_action(mut commands: Commands, player: Entity, kind: InventoryActionKind) {
    let action = PlayerInventoryAction { player, kind };
    commands.write_message(action.clone());
    commands.trigger(action);
}

fn set_view(sync: &mut MenuSync, slot: i16, stack: Option<&ItemStack>) {
    let view = usize::try_from(slot)
        .ok()
        .and_then(|index| sync.view.entry_mut(ViewSlot::Menu(index)));
    if let Some(view) = view {
        *view = SlotView::Stack(stack.cloned());
    }
}
