use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_inventory_menu::MenuOf;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_client_view::SlotView;
use mcrs_minecraft_inventory_client_view::ViewSlot;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_hash::HashError;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundContainerSetSlot;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetCursorItem;
use mcrs_minecraft_wire::VarInt;

use crate::menu_content::menu_content;
use crate::menu_content::wire_stack;
use crate::slot_stack::slot_stack;
use crate::wire_names::WireNames;
use mcrs_minecraft_inventory_server::MenuQueue;
use mcrs_minecraft_inventory_server::MenuSlots;
use mcrs_minecraft_inventory_server::MenuSync;
use mcrs_minecraft_player_holders::PlayerHolders;

#[derive(Default)]
pub(crate) struct SyncScratch {
    hashes: HashScratch,
    bytes: Vec<u8>,
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the slot list of a full content send moves into the outbound packet, and the packet owns its stack frames, so a patched stack whose frame does not fit inline is copied once out of the reused buffer"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(15))]
pub(crate) fn sync_menus(
    mut queue: ResMut<MenuQueue>,
    mut menus: Query<(Entity, &MenuOf, &MenuLayout, &MenuParts, &mut MenuSync)>,
    viewers: Query<(&Owner, &Menus, Option<&PlayerHolders>)>,
    holders: Query<&Slots>,
    mut stacks: Stacks,
    wire_names: WireNames,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut scratch: Local<SyncScratch>,
) {
    queue.settle();
    let SyncScratch { hashes, bytes } = &mut *scratch;
    let names = wire_names.names();
    for (menu, &MenuOf(viewer), layout, parts, mut sync) in &mut menus {
        let Ok((&Owner(session), viewer_menus, player_holders)) = viewers.get(viewer) else {
            continue;
        };
        if viewer_menus.open() != Some(menu) {
            continue;
        }
        let menu_slots = MenuSlots { layout, parts };
        let cursor = player_holders.map(PlayerHolders::cursor_slot);
        if queue.content.binary_search(&menu).is_ok() {
            let content = menu_content(
                &mut sync,
                menu_slots,
                cursor,
                &holders,
                &mut stacks,
                &names,
                bytes,
            );
            packets.write(to(session, PacketPayload::ContainerSetContent(content)));
            continue;
        }
        let entries = (0..usize::from(menu_slots.layout.len()))
            .map(ViewSlot::Menu)
            .chain([ViewSlot::Cursor]);
        for entry in entries {
            let slot = match entry {
                ViewSlot::Menu(index) => u16::try_from(index)
                    .ok()
                    .and_then(|index| menu_slots.slot(index)),
                ViewSlot::Cursor => cursor,
            };
            let stack = slot.and_then(|slot| slot_stack(&holders, slot));
            let Some(view) = sync.view().entry(entry) else {
                continue;
            };
            let send = match check(view, stack, &mut stacks, &names, hashes) {
                Check::Matches => continue,
                Check::Confirmed(value) => {
                    if let Some(view) = sync.view_mut().entry_mut(entry) {
                        *view = SlotView::Stack(value);
                    }
                    continue;
                }
                Check::Differs(value) => value,
                Check::Unhashable { value, error } => {
                    tracing::warn!(
                        "a stack of a player cannot be compared with its hash, so it is sent again: {error}"
                    );
                    value
                }
            };
            let wire = wire_stack(send.as_ref(), &names, bytes);
            let payload = match entry {
                ViewSlot::Menu(index) => {
                    let Ok(slot) = i16::try_from(index) else {
                        continue;
                    };
                    let state_id = sync.advance_state_id();
                    PacketPayload::ContainerSetSlot(ClientboundContainerSetSlot {
                        container_id: VarInt(i32::from(sync.container_id())),
                        state_seqno: VarInt(i32::from(state_id.get())),
                        slot,
                        item: wire,
                    })
                }
                ViewSlot::Cursor => {
                    PacketPayload::SetCursorItem(ClientboundSetCursorItem { contents: wire })
                }
            };
            if let Some(view) = sync.view_mut().entry_mut(entry) {
                *view = SlotView::Stack(send);
            }
            packets.write(to(session, payload));
        }
    }
    queue.content.clear();
}

enum Check {
    Matches,
    Confirmed(Option<ItemStack>),
    Differs(Option<ItemStack>),
    Unhashable {
        value: Option<ItemStack>,
        error: HashError,
    },
}

fn check(
    view: &SlotView,
    stack: Option<Entity>,
    stacks: &mut Stacks,
    names: &RegistryNames<'_>,
    hashes: &mut HashScratch,
) -> Check {
    let matches = match (view, stack) {
        (SlotView::Unknown, _) => false,
        (SlotView::Stack(None), None) => true,
        (SlotView::Stack(Some(sent)), Some(stack)) => stacks.equals_value(stack, sent),
        (SlotView::Stack(None), Some(stack)) => stacks.kind(stack).is_none(),
        (SlotView::Stack(Some(_)), None) => false,
        (SlotView::Hashed(_), _) => {
            let value = stack.and_then(|stack| stacks.to_value(stack));
            return match view.matches(value.as_ref(), names, hashes) {
                Ok(true) => Check::Confirmed(value),
                Ok(false) => Check::Differs(value),
                Err(error) => Check::Unhashable { value, error },
            };
        }
    };
    if matches {
        Check::Matches
    } else {
        Check::Differs(stack.and_then(|stack| stacks.to_value(stack)))
    }
}
