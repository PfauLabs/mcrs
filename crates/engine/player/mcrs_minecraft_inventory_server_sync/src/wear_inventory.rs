use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::{Changed, With};
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::SlotChanged;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_inventory_player::ArmourSlot;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_player_holders::PlayerHolders;

fn worn_slots(selected: Selected) -> [(EquipmentSlot, u16); 6] {
    [
        (EquipmentSlot::MainHand, u16::from(selected.0)),
        (EquipmentSlot::OffHand, OFF_HAND),
        (EquipmentSlot::Feet, ArmourSlot::Feet.index()),
        (EquipmentSlot::Legs, ArmourSlot::Legs.index()),
        (EquipmentSlot::Chest, ArmourSlot::Chest.index()),
        (EquipmentSlot::Head, ArmourSlot::Head.index()),
    ]
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn selection_changed(
    selections: Query<(), (Changed<Selected>, With<PlayerHolders>)>,
) -> bool {
    !selections.is_empty()
}

pub(crate) fn wear_inventory(
    mut changes: MessageReader<SlotChanged>,
    selections: Query<Entity, (Changed<Selected>, With<PlayerHolders>)>,
    players: Query<(&Slots, &Selected, Option<&Equipment>), With<PlayerHolders>>,
    mut stacks: Stacks,
    mut touched: Local<Vec<Entity>>,
    mut commands: Commands,
) {
    touched.extend(&selections);
    touched.extend(changes.read().map(|change| change.slot).filter_map(|slot| {
        let (_, &selected, _) = players.get(slot.holder).ok()?;
        worn_slots(selected)
            .iter()
            .any(|&(_, index)| index == slot.index)
            .then_some(slot.holder)
    }));
    touched.sort_unstable();
    touched.dedup();
    for player in touched.drain(..) {
        let Ok((slots, &selected, worn)) = players.get(player) else {
            continue;
        };
        let worn = worn.cloned().unwrap_or_default();
        let mut equipment = worn.clone();
        for (slot, index) in worn_slots(selected) {
            let stack = slots
                .get(usize::from(index))
                .and_then(|stack| stacks.to_value(stack));
            equipment.set(slot, stack.map(ItemStack::into_template));
        }
        if equipment != worn {
            commands.entity(player).try_insert(equipment);
        }
    }
}
