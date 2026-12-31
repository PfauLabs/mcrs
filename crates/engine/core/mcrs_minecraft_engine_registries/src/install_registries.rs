use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_table::collision_table;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::{CurrentRegistries, Registries};

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the registries declare no block tags, so the collision tables cannot be baked")]
pub struct NoBlockTags;

pub fn install_registries(
    world: &mut World,
    registries: Registries,
    blocks: Blocks,
    items: Items,
) -> Result<(), NoBlockTags> {
    let tags = registries.tags::<Block>().ok_or(NoBlockTags)?;
    let tables = Tables::new(collision_table(&blocks, &tags));
    world.insert_resource(Baked::new(tables));
    world.insert_resource(CurrentRegistries::new(registries));
    world.insert_resource(blocks);
    world.insert_resource(items);
    Ok(())
}

pub fn copy_registries(host: &World, dimension: &mut World) {
    copy_resource::<CurrentRegistries>(host, dimension);
    copy_resource::<Blocks>(host, dimension);
    copy_resource::<Items>(host, dimension);
    copy_resource::<ItemTable>(host, dimension);
    copy_resource::<Baked<Tables>>(host, dimension);
}

pub fn copy_resource<R: Resource + Clone>(host: &World, dimension: &mut World) {
    if let Some(resource) = host.get_resource::<R>() {
        dimension.insert_resource(resource.clone());
    }
}

pub fn copy_resource_or_default<R: Resource + Clone + Default>(
    host: &World,
    dimension: &mut World,
) {
    dimension.insert_resource(host.get_resource::<R>().cloned().unwrap_or_default());
}
