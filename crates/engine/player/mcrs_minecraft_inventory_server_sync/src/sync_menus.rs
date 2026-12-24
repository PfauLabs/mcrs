use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_inventory_menu::HolderMenus;
use mcrs_minecraft_engine_inventory_menu::MenuOf;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::SlotChanged;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_client_view::SlotView;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundContainerSetSlot;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetCursorItem;
use mcrs_minecraft_wire::VarInt;

use crate::menu_content::SyncedMenu;
use crate::menu_content::menu_content;
use crate::menu_content::wire_stack;
use crate::menu_sync::MenuSync;
use crate::slot_stack::slot_stack;
use crate::sync_work::Entry;
use crate::sync_work::SyncWork;
use crate::unshown_entries::unshown_entries;
use crate::wire_names::WireNames;
use mcrs_minecraft_inventory_server::ContainerId;
use mcrs_minecraft_inventory_server::MenuSlots;
use mcrs_minecraft_player_holders::PlayerHolders;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Dirty {
    menu: Entity,
    entry: Entry,
}

#[derive(Default)]
pub(crate) struct SyncScratch {
    hashes: HashScratch,
    bytes: Vec<u8>,
    dirty: Vec<Dirty>,
    resends: Vec<Entity>,
}

type MenuItem<'a> = (
    &'a MenuOf,
    &'a MenuLayout,
    &'a MenuParts,
    &'a ContainerId,
    &'a mut MenuSync,
);

pub(crate) fn sync_menus(
    mut work: MessageReader<SyncWork>,
    mut changes: MessageReader<SlotChanged>,
    index: Res<HolderMenus>,
    parents: Query<&'static ChildOf>,
    mut menus: Query<MenuItem<'static>>,
    viewers: Query<(
        &'static Owner,
        &'static Menus,
        Option<&'static PlayerHolders>,
    )>,
    holders: Query<&Slots>,
    mut stacks: Stacks,
    wire_names: WireNames,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut scratch: Local<SyncScratch>,
) {
    let SyncScratch {
        hashes,
        bytes,
        dirty,
        resends,
    } = &mut *scratch;
    collect(
        work.read(),
        changes.read().map(|change| change.slot),
        Marks {
            index: &index,
            parents: &parents,
            menus: &menus,
            viewers: &viewers,
        },
        dirty,
        resends,
    );
    let names = wire_names.names();
    for &menu in resends.iter() {
        let Ok((&MenuOf(viewer), layout, parts, &container_id, mut sync)) = menus.get_mut(menu)
        else {
            continue;
        };
        let Ok((&Owner(session), viewer_menus, player_holders)) = viewers.get(viewer) else {
            continue;
        };
        if viewer_menus.open() != Some(menu) {
            sync.view_mut().forget();
            continue;
        }
        let content = menu_content(
            SyncedMenu {
                container_id,
                sync: &mut sync,
            },
            MenuSlots { layout, parts },
            player_holders.map(PlayerHolders::cursor_slot),
            &holders,
            &mut stacks,
            &names,
            bytes,
        );
        packets.write(to(session, PacketPayload::ContainerSetContent(content)));
        mark_unshown(viewer, viewer_menus, menu, &menus, dirty);
    }
    let mut corrected = None;
    let mut next = 0;
    while let Some(&Dirty { menu, entry }) = dirty.get(next) {
        next += 1;
        if resends.binary_search(&menu).is_ok() {
            continue;
        }
        let Ok((&MenuOf(viewer), layout, parts, &container_id, mut sync)) = menus.get_mut(menu)
        else {
            continue;
        };
        let Ok((&Owner(session), viewer_menus, player_holders)) = viewers.get(viewer) else {
            continue;
        };
        let Some(view) = sync.view().entry(entry.view_slot()) else {
            continue;
        };
        let is_open = viewer_menus.open() == Some(menu);
        if !is_open && !matches!(view, SlotView::Unknown) {
            continue;
        }
        let slot = match entry {
            Entry::Menu(index) => MenuSlots { layout, parts }.slot(index),
            Entry::Cursor => player_holders.map(PlayerHolders::cursor_slot),
        };
        let stack = slot.and_then(|slot| slot_stack(&holders, slot));
        let send = match check(view, stack, &mut stacks, &names, hashes) {
            Check::Matches => continue,
            Check::Confirmed(value) => {
                sync.know(entry.view_slot(), value);
                continue;
            }
            Check::Differs(value) => value,
        };
        let Some(payload) = slot_payload(
            entry,
            wire_stack(send.as_ref(), &names, bytes),
            container_id,
            &mut sync,
        ) else {
            continue;
        };
        sync.know(entry.view_slot(), send);
        packets.write(to(session, payload));
        if is_open && corrected != Some(menu) {
            corrected = Some(menu);
            mark_unshown(viewer, viewer_menus, menu, &menus, dirty);
        }
    }
    dirty.clear();
    resends.clear();
}

fn mark_unshown(
    viewer: Entity,
    viewer_menus: &Menus,
    open: Entity,
    menus: &Query<MenuItem<'static>>,
    dirty: &mut Vec<Dirty>,
) {
    let Some(first) = viewer_menus.iter().next() else {
        return;
    };
    let slots = |menu| {
        let (_, layout, parts, ..) = menus.get(menu).ok()?;
        Some(MenuSlots { layout, parts })
    };
    let (Some(first_slots), Some(open_slots)) = (slots(first), slots(open)) else {
        return;
    };
    let entries = unshown_entries(viewer, first_slots, open_slots);
    dirty.extend(entries.map(|entry| Dirty {
        menu: first,
        entry: Entry::Menu(entry),
    }));
}

fn slot_payload(
    entry: Entry,
    wire: WireStack,
    ContainerId(container_id): ContainerId,
    sync: &mut MenuSync,
) -> Option<PacketPayload> {
    Some(match entry {
        Entry::Menu(index) => {
            let slot = i16::try_from(index).ok()?;
            let state_id = sync.advance_state_id();
            PacketPayload::ContainerSetSlot(ClientboundContainerSetSlot {
                container_id: VarInt(i32::from(container_id)),
                state_seqno: VarInt(i32::from(state_id.get())),
                slot,
                item: wire,
            })
        }
        Entry::Cursor => PacketPayload::SetCursorItem(ClientboundSetCursorItem { contents: wire }),
    })
}

struct Marks<'a, 'w, 's> {
    index: &'a HolderMenus,
    parents: &'a Query<'w, 's, &'static ChildOf>,
    menus: &'a Query<'w, 's, MenuItem<'static>>,
    viewers: &'a Query<
        'w,
        's,
        (
            &'static Owner,
            &'static Menus,
            Option<&'static PlayerHolders>,
        ),
    >,
}

fn collect<'m>(
    work: impl Iterator<Item = &'m SyncWork>,
    changes: impl Iterator<Item = SlotRef>,
    marks: Marks,
    dirty: &mut Vec<Dirty>,
    resends: &mut Vec<Entity>,
) {
    for work in work {
        match *work {
            SyncWork::Entry { menu, entry } => dirty.push(Dirty { menu, entry }),
            SyncWork::Menu { menu } => {
                if let Ok((_, layout, ..)) = marks.menus.get(menu) {
                    dirty.extend(
                        (0..layout.len())
                            .map(Entry::Menu)
                            .chain([Entry::Cursor])
                            .map(|entry| Dirty { menu, entry }),
                    );
                }
            }
            SyncWork::Resend { menu } => resends.push(menu),
        }
    }
    for slot in changes {
        mark_slot(slot, &marks, dirty);
    }
    dirty.sort_unstable();
    dirty.dedup();
    resends.sort_unstable();
    resends.dedup();
}

fn mark_slot(slot: SlotRef, marks: &Marks, dirty: &mut Vec<Dirty>) {
    let Marks {
        index,
        parents,
        menus,
        viewers,
    } = *marks;
    let is_open = |menu: Entity, viewer: Entity| {
        viewers
            .get(viewer)
            .is_ok_and(|(_, viewer_menus, _)| viewer_menus.open() == Some(menu))
    };
    for &menu in index.menus_of(slot.holder) {
        let Ok((&MenuOf(viewer), layout, parts, ..)) = menus.get(menu) else {
            continue;
        };
        if !is_open(menu, viewer) {
            continue;
        }
        let menu_slots = MenuSlots { layout, parts };
        dirty.extend(menu_slots.entries_of(slot).map(|entry| Dirty {
            menu,
            entry: Entry::Menu(entry),
        }));
    }
    if let Ok(child_of) = parents.get(slot.holder)
        && let Ok((_, viewer_menus, Some(player_holders))) = viewers.get(child_of.parent())
        && player_holders.cursor_slot() == slot
        && let Some(open) = viewer_menus.open()
    {
        dirty.push(Dirty {
            menu: open,
            entry: Entry::Cursor,
        });
    }
}

enum Check {
    Matches,
    Confirmed(Option<ItemStack>),
    Differs(Option<ItemStack>),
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
                Err(error) => {
                    tracing::warn!(
                        "a stack of a player cannot be compared with its hash, so it is sent again: {error}"
                    );
                    Check::Differs(value)
                }
            };
        }
    };
    if matches {
        Check::Matches
    } else {
        Check::Differs(stack.and_then(|stack| stacks.to_value(stack)))
    }
}
