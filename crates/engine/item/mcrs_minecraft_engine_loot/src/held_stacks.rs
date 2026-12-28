use alloc::vec::Vec;
use core::array;

use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Query, SystemParam};
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_inventory_player::{ArmourSlot, INVENTORY_SLOTS, MAIN, OFF_HAND};
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_predicate::ItemSubject;
use mcrs_minecraft_item_stack::ItemStack;

const MAIN_HAND_NUMBER: u16 = 98;
const OFF_HAND_NUMBER: u16 = 99;
const FEET_NUMBER: u16 = 100;
const LEGS_NUMBER: u16 = 101;
const CHEST_NUMBER: u16 = 102;
const HEAD_NUMBER: u16 = 103;
const BODY_NUMBER: u16 = 105;
const SADDLE_NUMBER: u16 = 106;

#[derive(SystemParam)]
pub(crate) struct Inventories<'w, 's> {
    players: Query<'w, 's, (&'static Slots, &'static Selected)>,
    stacks: Option<Stacks<'w, 's>>,
}

pub(crate) struct HeldStacks {
    entity: Entity,
    selected: u16,
    stacks: [Option<ItemStack>; INVENTORY_SLOTS as usize],
}

impl HeldStacks {
    fn index(&self, number: u16) -> Option<u16> {
        let armour = |slot: ArmourSlot| Some(slot.index());
        match number {
            MAIN_HAND_NUMBER => Some(self.selected),
            OFF_HAND_NUMBER => Some(OFF_HAND),
            FEET_NUMBER => armour(ArmourSlot::Feet),
            LEGS_NUMBER => armour(ArmourSlot::Legs),
            CHEST_NUMBER => armour(ArmourSlot::Chest),
            HEAD_NUMBER => armour(ArmourSlot::Head),
            _ => MAIN.contains(&number).then_some(number),
        }
    }
}

impl Inventories<'_, '_> {
    pub(crate) fn read(&mut self, entity: Entity, held: &mut Vec<HeldStacks>) {
        let Ok((slots, selected)) = self.players.get(entity) else {
            return;
        };
        let Some(stacks) = self.stacks.as_mut() else {
            return;
        };
        held.push(HeldStacks {
            entity,
            selected: u16::from(selected.0),
            stacks: array::from_fn(|index| {
                slots.get(index).and_then(|stack| stacks.to_value(stack))
            }),
        });
    }
}

pub(crate) fn slot(held: &[HeldStacks], entity: Entity, number: u16) -> Option<ItemSubject<'_>> {
    let held = held.iter().find(|held| held.entity == entity)?;
    let stack = held.stacks.get(usize::from(held.index(number)?))?;
    Some(
        stack
            .as_ref()
            .map_or(ItemSubject::Empty, ItemSubject::Stack),
    )
}

pub(crate) fn equipment(
    held: &[HeldStacks],
    entity: Entity,
    equipment: EquipmentSlot,
) -> Option<ItemSubject<'_>> {
    let number = match equipment {
        EquipmentSlot::MainHand => MAIN_HAND_NUMBER,
        EquipmentSlot::OffHand => OFF_HAND_NUMBER,
        EquipmentSlot::Feet => FEET_NUMBER,
        EquipmentSlot::Legs => LEGS_NUMBER,
        EquipmentSlot::Chest => CHEST_NUMBER,
        EquipmentSlot::Head => HEAD_NUMBER,
        EquipmentSlot::Body => BODY_NUMBER,
        EquipmentSlot::Saddle => SADDLE_NUMBER,
    };
    slot(held, entity, number).or_else(|| {
        held.iter()
            .any(|held| held.entity == entity)
            .then_some(ItemSubject::Empty)
    })
}
