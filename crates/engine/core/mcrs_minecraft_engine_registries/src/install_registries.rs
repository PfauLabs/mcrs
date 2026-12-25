use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::{CurrentRegistries, Registries};

pub fn install_registries(world: &mut World, registries: Registries, blocks: Blocks, items: Items) {
    world.insert_resource(CurrentRegistries::new(registries));
    world.insert_resource(blocks);
    world.insert_resource(items);
}

pub fn copy_registries(host: &World, dimension: &mut World) {
    copy::<CurrentRegistries>(host, dimension);
    copy::<Blocks>(host, dimension);
    copy::<Items>(host, dimension);
    copy::<ItemTable>(host, dimension);
}

fn copy<R: Resource + Clone>(host: &World, dimension: &mut World) {
    if let Some(resource) = host.get_resource::<R>() {
        dimension.insert_resource(resource.clone());
    }
}
