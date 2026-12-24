use alloc::vec::Vec;
use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::RemovedComponents;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::{Changed, Or, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::EquipmentCommandsExt;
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

use crate::inventory_sync_plugin::InventoryServerSet;

#[derive(Debug, Default)]
pub struct InventoryEquipmentPlugin;

impl Plugin for InventoryEquipmentPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DimInventoryEquipmentPlugin);
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DimInventoryEquipmentPlugin;

impl Plugin for DimInventoryEquipmentPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SlotChanged>().add_systems(
            FixedUpdate,
            wear_inventory
                .run_if(on_message::<SlotChanged>.or_eager(player_changed))
                .in_set(InventoryServerSet::Sync),
        );
    }
}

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

type PlayerChange = (
    Or<(Changed<Selected>, Changed<Equipment>)>,
    With<PlayerHolders>,
);

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn player_changed(
    players: Query<(), PlayerChange>,
    stripped: RemovedComponents<Equipment>,
) -> bool {
    !players.is_empty() || !stripped.is_empty()
}

fn wear_inventory(
    mut changes: MessageReader<SlotChanged>,
    mut stripped: RemovedComponents<Equipment>,
    changed: Query<Entity, PlayerChange>,
    players: Query<(&Slots, &Selected, Option<&Equipment>), With<PlayerHolders>>,
    mut stacks: Stacks,
    mut touched: Local<Vec<Entity>>,
    mut commands: Commands,
) {
    touched.extend(&changed);
    touched.extend(stripped.read());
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
        for (slot, index) in worn_slots(selected) {
            let stack = slots
                .get(usize::from(index))
                .and_then(|stack| stacks.to_value(stack))
                .map(ItemStack::into_template);
            if worn.and_then(|worn| worn.get(slot)) != stack.as_ref() {
                commands.entity(player).set_equipment_slot(slot, stack);
            }
        }
    }
}
