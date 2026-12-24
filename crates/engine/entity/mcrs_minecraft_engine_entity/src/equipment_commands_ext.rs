use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack::ItemTemplate;

pub trait EquipmentCommandsExt {
    fn set_equipment_slot(&mut self, slot: EquipmentSlot, stack: Option<ItemTemplate>)
    -> &mut Self;
}

impl EquipmentCommandsExt for EntityCommands<'_> {
    fn set_equipment_slot(
        &mut self,
        slot: EquipmentSlot,
        stack: Option<ItemTemplate>,
    ) -> &mut Self {
        self.queue_silenced(move |mut entity: EntityWorldMut| {
            let worn = entity.get::<Equipment>();
            if worn.and_then(|worn| worn.get(slot)) == stack.as_ref() {
                return;
            }
            let mut equipment = worn.cloned().unwrap_or_default();
            equipment.set(slot, stack);
            entity.insert(equipment);
        })
    }
}
