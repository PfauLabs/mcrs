use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_inventory_server::InventoryServerPlugin;
use mcrs_minecraft_inventory_server_decode::InventoryDecodePlugin;
use mcrs_minecraft_inventory_server_sync::InventorySyncPlugin;
use mcrs_minecraft_inventory_server_sync::MenuSync;
use mcrs_minecraft_item_equipment::Equippable;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;

pub use crate::fixture::*;

pub fn app() -> App {
    let mut app = gameplay_app();
    app.add_plugins((
        InventoryServerPlugin,
        InventoryDecodePlugin,
        InventorySyncPlugin,
        InventoryPersistencePlugin,
    ));
    app
}

pub fn equippable(slot: &str) -> NbtCompound {
    let mut saved = NbtCompound::new();
    saved.put("slot", NbtTag::String(slot.to_owned()));
    saved
}

pub fn wearing(stack: ItemStack, equippable: &NbtCompound, names: &impl NameLookup) -> ItemStack {
    let component = <Equippable<'static> as Typed>::TYPE;
    let mut bytes = Vec::new();
    read_saved_bytes(
        component,
        &NbtTag::Compound(equippable.clone()),
        names,
        &mut bytes,
    )
    .expect("the saved form is an equippable")
    .expect("the equippable type has a shape");
    let mut template = stack.into_template();
    template.put_entry(PatchEntry::Value(UndecodedWireValue::new(component, bytes)));
    ItemStack::normalize(template, &*TABLE)
}

pub fn first_menu_sync(world: &World, player: Entity) -> &MenuSync {
    let first = world
        .get::<Menus>(player)
        .and_then(|menus| menus.iter().next())
        .expect("a restored player has the inventory menu");
    world
        .get::<MenuSync>(first)
        .expect("the inventory menu has a client view")
}
