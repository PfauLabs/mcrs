use alloc::vec::Vec;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_client_view::SlotView;
use mcrs_minecraft_inventory_client_view::ViewSlot;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundContainerSetContent;
use mcrs_minecraft_wire::VarInt;

use crate::sent_stack::SentStack;
use crate::slot_stack::slot_stack;
use mcrs_minecraft_inventory_server::MenuSlots;
use mcrs_minecraft_inventory_server::MenuSync;

pub(crate) fn menu_content(
    sync: &mut MenuSync,
    menu: MenuSlots,
    cursor: Option<SlotRef>,
    holders: &Query<&Slots>,
    stacks: &mut Stacks,
    names: &RegistryNames<'_>,
    bytes: &mut Vec<u8>,
) -> ClientboundContainerSetContent {
    let state_id = sync.advance_state_id();
    let mut slot_data = Vec::with_capacity(usize::from(menu.layout.len()));
    for index in 0..menu.layout.len() {
        let stack = menu
            .slot(index)
            .and_then(|slot| slot_stack(holders, slot))
            .and_then(|stack| stacks.to_value(stack));
        let sent = SentStack::of(stack, names, bytes);
        slot_data.push(sent.wire);
        if let Some(view) = sync
            .view_mut()
            .entry_mut(ViewSlot::Menu(usize::from(index)))
        {
            *view = SlotView::Stack(sent.stack);
        }
    }
    let cursor = cursor
        .and_then(|slot| slot_stack(holders, slot))
        .and_then(|stack| stacks.to_value(stack));
    let carried = SentStack::of(cursor, names, bytes);
    if let Some(view) = sync.view_mut().entry_mut(ViewSlot::Cursor) {
        *view = SlotView::Stack(carried.stack);
    }
    ClientboundContainerSetContent {
        container_id: VarInt(i32::from(sync.container_id())),
        state_seqno: VarInt(i32::from(state_id.get())),
        slot_data,
        carried_item: carried.wire,
    }
}
