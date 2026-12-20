use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_inventory_menu::CloseOrigin;
use mcrs_minecraft_engine_inventory_menu::MenuClosed;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_inventory_client_view::SlotView;
use mcrs_minecraft_inventory_client_view::ViewSlot;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundContainerClose;
use mcrs_minecraft_wire::VarInt;

use crate::menu_sync::MenuSync;
use crate::sync_work::SyncWork;
use mcrs_minecraft_inventory_server::ContainerId;
use mcrs_minecraft_inventory_server::MenuSlots;

pub(crate) fn close_menu_sync(
    closed: On<MenuClosed>,
    viewers: Query<(&Menus, Option<&Owner>)>,
    mut menus: Query<(&MenuLayout, &MenuParts, &ContainerId, &mut MenuSync)>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut work: MessageWriter<SyncWork>,
) {
    let MenuClosed {
        viewer,
        menu,
        origin,
    } = *closed;
    let Ok((viewer_menus, owner)) = viewers.get(viewer) else {
        return;
    };
    let Some(first) = viewer_menus.iter().next() else {
        return;
    };
    if first == menu {
        return;
    }
    work.write(SyncWork::Menu { menu: first });
    let Ok([closing, inventory]) = menus.get_many_mut([menu, first]) else {
        return;
    };
    let (closing_layout, closing_parts, &ContainerId(container_id), closing_sync) = closing;
    let (first_layout, first_parts, _, mut first_sync) = inventory;
    let closing_slots = MenuSlots {
        layout: closing_layout,
        parts: closing_parts,
    };
    let first_slots = MenuSlots {
        layout: first_layout,
        parts: first_parts,
    };
    for index in 0..first_slots.layout.len() {
        let Some(slot) = first_slots.slot(index) else {
            continue;
        };
        let shared =
            (0..closing_slots.layout.len()).find(|&other| closing_slots.slot(other) == Some(slot));
        let Some(view) = shared.and_then(|other| {
            closing_sync
                .view()
                .entry(ViewSlot::Menu(usize::from(other)))
        }) else {
            continue;
        };
        if let Some(target) = first_sync
            .view_mut()
            .entry_mut(ViewSlot::Menu(usize::from(index)))
        {
            target.clone_from(view);
        }
    }
    if let Some(cursor) = first_sync.view_mut().entry_mut(ViewSlot::Cursor) {
        *cursor = SlotView::Stack(None);
    }
    if origin == CloseOrigin::Game
        && let Some(&Owner(session)) = owner
    {
        let packet = ClientboundContainerClose {
            container_id: VarInt(i32::from(container_id)),
        };
        packets.write(to(session, PacketPayload::ContainerClose(packet)));
    }
}
