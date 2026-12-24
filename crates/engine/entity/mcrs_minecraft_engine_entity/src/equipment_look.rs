use bevy_ecs::component::Component;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack::ItemTemplate;

#[derive(Clone, Debug, PartialEq)]
pub enum SlotLook {
    Empty,
    Stack(ItemTemplate),
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
#[component(immutable)]
pub struct EquipmentLook {
    slots: [Option<SlotLook>; EquipmentSlot::ALL.len()],
}

impl EquipmentLook {
    pub fn set(&mut self, slot: EquipmentSlot, look: Option<SlotLook>) {
        if let Some(held) = self.slots.get_mut(slot as usize) {
            *held = look;
        }
    }

    #[must_use]
    pub fn get(&self, slot: EquipmentSlot) -> Option<&SlotLook> {
        self.slots.get(slot as usize).and_then(Option::as_ref)
    }
}
