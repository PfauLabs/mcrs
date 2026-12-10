use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_table::ItemTable;

pub fn spawn_stack(mut entity: EntityWorldMut, value: ItemStack) {
    let known = (entity.world().get_resource::<ItemTable>())
        .and_then(|table| table.prototypes().prototype(value.kind()))
        .is_some();
    if !known {
        entity.despawn();
        return;
    }
    entity.insert((
        value.kind(),
        value.count(),
        value.as_template().patch().clone(),
    ));
}
