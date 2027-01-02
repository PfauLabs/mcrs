use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_world::DimensionPlugin;
use mcrs_minecraft_inventory_server::InventoryServerPlugin;
use mcrs_minecraft_inventory_server_decode::InventoryDecodePlugin;
use mcrs_minecraft_inventory_server_sync::InventorySyncPlugin;
use mcrs_minecraft_inventory_server_sync::MenuSync;
use mcrs_minecraft_item_equipment::Equippable;
use mcrs_minecraft_item_shape::NameIds;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_protocol::table::Row;
use mcrs_minecraft_wire::Encode;

pub use crate::fixture::*;

pub fn app() -> App {
    let mut app = gameplay_app();
    app.add_plugins((
        DimensionPlugin,
        InventoryServerPlugin,
        InventoryDecodePlugin,
        InventorySyncPlugin,
    ));
    add_persistence(&mut app);
    app
}

pub fn equippable(slot: &str) -> Compound {
    let mut saved = Compound::new();
    saved.insert("slot", Tag::from(slot.to_owned()));
    saved
}

pub fn wearing(stack: ItemStack, equippable: &Compound, names: &impl NameIds) -> ItemStack {
    let component = <Equippable<'static> as Typed>::TYPE;
    let mut bytes = Vec::new();
    read_saved_bytes(
        component,
        &Tag::Compound(equippable.clone()),
        names,
        &mut bytes,
    )
    .expect("the saved form is an equippable")
    .expect("the equippable type has a shape");
    let mut template = stack.into_template();
    template.put_entry(PatchEntry::Value(UndecodedWireValue::new(component, bytes)));
    ItemStack::normalize(template, &*TABLE)
}

pub(crate) fn receive<R: Row>(world: &mut World, player: Entity, packet: &impl Encode) {
    let mut body = Vec::new();
    packet.encode(&mut body).expect("the packet encodes");
    world.trigger(Received::<R>::new(player, body.into()));
    world.flush();
}

pub fn first_menu_sync(world: &World, player: Entity) -> &MenuSync {
    let first = world
        .get::<Menus>(player)
        .and_then(Menus::first)
        .expect("a restored player has the inventory menu");
    world
        .get::<MenuSync>(first)
        .expect("the inventory menu has a client view")
}
