use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_inventory_server::InventoryInput;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_network::event::Received;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCreativeModeSlot;
use mcrs_minecraft_registries::CurrentRegistries;

pub(crate) fn set_creative_mode_slot(
    received: On<Received<ServerboundSetCreativeModeSlot>>,
    table: Res<ItemTable>,
    registries: Res<CurrentRegistries>,
    vitals: Query<&Vitals>,
    mut inputs: MessageWriter<InventoryInput>,
) {
    if vitals
        .get(received.entity)
        .is_ok_and(|vitals| !vitals.has_health())
    {
        return;
    }
    let unlimited = NbtBudget {
        bytes: u64::MAX,
        tags: u64::MAX,
    };
    let read = mcrs_minecraft_nbt::with_nbt_budget(unlimited, || {
        let packet = received.packet()?;
        let names = RegistryNames::new(&registries, &table);
        let stack = packet.item.read(&names).ok()?;
        Some((
            packet.slot,
            stack.map(|stack| ItemStack::normalize(stack, &names)),
        ))
    });
    let Ok(Some((slot, stack))) = read else {
        return;
    };
    inputs.write(InventoryInput::CreativeSet {
        player: received.entity,
        slot,
        stack,
    });
}
