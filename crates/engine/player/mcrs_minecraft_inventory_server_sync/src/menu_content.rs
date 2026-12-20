use alloc::vec::Vec;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_client_view::SlotView;
use mcrs_minecraft_inventory_client_view::ViewSlot;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundContainerSetContent;
use mcrs_minecraft_wire::VarInt;

use crate::menu_sync::MenuSync;
use crate::slot_stack::slot_stack;
use mcrs_minecraft_inventory_server::ContainerId;
use mcrs_minecraft_inventory_server::MenuSlots;

pub(crate) struct SyncedMenu<'a> {
    pub(crate) container_id: ContainerId,
    pub(crate) sync: &'a mut MenuSync,
}

pub(crate) fn menu_content(
    SyncedMenu {
        container_id: ContainerId(container_id),
        sync,
    }: SyncedMenu,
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
        slot_data.push(wire_stack(stack.as_ref(), names, bytes));
        if let Some(view) = sync
            .view_mut()
            .entry_mut(ViewSlot::Menu(usize::from(index)))
        {
            *view = SlotView::Stack(stack);
        }
    }
    let cursor = cursor
        .and_then(|slot| slot_stack(holders, slot))
        .and_then(|stack| stacks.to_value(stack));
    let carried_item = wire_stack(cursor.as_ref(), names, bytes);
    if let Some(view) = sync.view_mut().entry_mut(ViewSlot::Cursor) {
        *view = SlotView::Stack(cursor);
    }
    ClientboundContainerSetContent {
        container_id: VarInt(i32::from(container_id)),
        state_seqno: VarInt(i32::from(state_id.get())),
        slot_data,
        carried_item,
    }
}

pub(crate) fn wire_stack(
    stack: Option<&ItemStack>,
    names: &RegistryNames<'_>,
    bytes: &mut Vec<u8>,
) -> WireStack {
    let Some(stack) = stack else {
        return WireStack::EMPTY;
    };
    WireStack::write_into(Some(stack.as_template()), names, bytes).unwrap_or_else(|error| {
        tracing::warn!("a stack of a player has no wire form: {error:?}");
        WireStack::EMPTY
    })
}
