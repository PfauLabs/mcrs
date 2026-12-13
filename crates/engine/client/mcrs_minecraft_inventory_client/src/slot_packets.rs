use crate::CreativeScreen;
use crate::StackNames;
use crate::local_inventory::LocalInventory;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundContainerSetContent;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundContainerSetSlot;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetCursorItem;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetPlayerInventory;

pub(crate) fn container_set_content(
    received: On<Received<ClientboundContainerSetContent>>,
    mut inventory: LocalInventory,
    names: StackNames,
    mut entries: Local<Vec<Option<SlotRef>>>,
) {
    let (Some(packet), Some(names)) = (received.packet(), names.names()) else {
        return;
    };
    let Some(menu) = inventory.menu_of(packet.container_id.0) else {
        return;
    };
    inventory.collect_entries(menu, packet.slot_data.len(), &mut entries);
    let mut first_error = None;
    let mut failed = 0_usize;
    for (slot, wire) in entries.iter().zip(&packet.slot_data) {
        let Some(slot) = *slot else {
            continue;
        };
        if let Err(error) = inventory.set(slot, wire, &names) {
            first_error.get_or_insert(error);
            failed = failed.saturating_add(1);
        }
    }
    inventory.set_state_id(menu, packet.state_seqno.0);
    if inventory.is_open(menu)
        && let Err(error) = inventory.set(inventory.cursor(), &packet.carried_item, &names)
    {
        first_error.get_or_insert(error);
        failed = failed.saturating_add(1);
    }
    if let Some(error) = first_error {
        tracing::warn!(%error, failed, "stacks from the server have no value");
    }
}

pub(crate) fn container_set_slot(
    received: On<Received<ClientboundContainerSetSlot>>,
    mut inventory: LocalInventory,
    names: StackNames,
) {
    let (Some(packet), Some(names)) = (received.packet(), names.names()) else {
        return;
    };
    let Some(menu) = inventory.menu_of(packet.container_id.0) else {
        return;
    };
    let Some(slot) = u16::try_from(packet.slot)
        .ok()
        .and_then(|index| inventory.entry(menu, index))
    else {
        return;
    };
    if let Err(error) = inventory.set(slot, &packet.item, &names) {
        tracing::warn!(%error, "a stack from the server has no value");
    }
    inventory.set_state_id(menu, packet.state_seqno.0);
}

pub(crate) fn set_cursor_item(
    received: On<Received<ClientboundSetCursorItem>>,
    mut inventory: LocalInventory,
    names: StackNames,
    creative: Query<(), With<CreativeScreen>>,
) {
    if (inventory.inventory_menu()).is_some_and(|menu| creative.contains(menu)) {
        return;
    }
    let (Some(packet), Some(names)) = (received.packet(), names.names()) else {
        return;
    };
    if let Err(error) = inventory.set(inventory.cursor(), &packet.contents, &names) {
        tracing::warn!(%error, "a stack from the server has no value");
    }
}

pub(crate) fn set_player_inventory(
    received: On<Received<ClientboundSetPlayerInventory>>,
    mut inventory: LocalInventory,
    names: StackNames,
) {
    let (Some(packet), Some(names)) = (received.packet(), names.names()) else {
        return;
    };
    if let Ok(index) = u16::try_from(packet.slot.0) {
        let slot = SlotRef {
            holder: inventory.player(),
            index,
        };
        if let Err(error) = inventory.set(slot, &packet.contents, &names) {
            tracing::warn!(%error, "a stack from the server has no value");
        }
    }
}
