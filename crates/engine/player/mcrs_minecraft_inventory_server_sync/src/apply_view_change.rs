use bevy_ecs::message::MessageWriter;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::SlotResend;
use mcrs_minecraft_inventory_client_view::ClickSync;
use mcrs_minecraft_inventory_client_view::SlotView;
use mcrs_minecraft_inventory_client_view::ViewSlot;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_inventory_server::InventoryInput;
use mcrs_minecraft_inventory_server::MenuSlots;
use mcrs_minecraft_inventory_server::MenuViewChange;

use crate::menu_sync::MenuSync;
use crate::sync_work::Entry;
use crate::sync_work::SyncWork;

pub(crate) fn apply_view_change(
    change: On<MenuViewChange>,
    inputs: Res<Messages<InventoryInput>>,
    viewers: Query<&Menus>,
    mut menus: Query<(&MenuLayout, &MenuParts, &mut MenuSync)>,
    mut work: MessageWriter<SyncWork>,
) {
    match *change {
        MenuViewChange::Resend { menu } => {
            work.write(SyncWork::Resend { menu });
        }
        MenuViewChange::Click { menu, input } => {
            let Some((
                InventoryInput::Click {
                    state_id,
                    changed,
                    carried,
                    ..
                },
                _,
            )) = inputs.get_message(input.id)
            else {
                return;
            };
            let Ok((_, _, mut sync)) = menus.get_mut(menu) else {
                return;
            };
            if let ClickSync::FullContent = sync.state_id().sync_after_click(*state_id) {
                work.write(SyncWork::Resend { menu });
                return;
            }
            for claim in changed {
                if let Some(view) = sync
                    .view_mut()
                    .entry_mut(ViewSlot::Menu(usize::from(claim.index)))
                {
                    view.clone_from(&claim.view);
                    work.write(SyncWork::Entry {
                        menu,
                        entry: Entry::Menu(claim.index),
                    });
                }
            }
            if let Some(cursor) = sync.view_mut().entry_mut(ViewSlot::Cursor) {
                cursor.clone_from(carried);
                work.write(SyncWork::Entry {
                    menu,
                    entry: Entry::Cursor,
                });
            }
        }
        MenuViewChange::CreativeSet { player, input } => {
            let Some((InventoryInput::CreativeSet { slot, stack, .. }, _)) =
                inputs.get_message(input.id)
            else {
                return;
            };
            let Some(first) = viewers
                .get(player)
                .ok()
                .and_then(|menus| menus.iter().next())
            else {
                return;
            };
            let (Ok((_, _, mut sync)), Ok(index)) = (menus.get_mut(first), u16::try_from(*slot))
            else {
                return;
            };
            if let Some(view) = sync
                .view_mut()
                .entry_mut(ViewSlot::Menu(usize::from(index)))
            {
                *view = SlotView::Stack(stack.clone());
                work.write(SyncWork::Entry {
                    menu: first,
                    entry: Entry::Menu(index),
                });
            }
        }
        MenuViewChange::RejectedSwap { player, selected } => {
            for index in [u16::from(selected), OFF_HAND] {
                let slot = SlotRef {
                    holder: player,
                    index,
                };
                forget(slot, &viewers, menus.reborrow(), &mut work);
            }
        }
    }
}

pub(crate) fn resend_slot(
    resend: On<SlotResend>,
    viewers: Query<&Menus>,
    menus: Query<(&MenuLayout, &MenuParts, &mut MenuSync)>,
    mut work: MessageWriter<SyncWork>,
) {
    forget(resend.slot, &viewers, menus, &mut work);
}

fn forget(
    slot: SlotRef,
    viewers: &Query<&Menus>,
    mut menus: Query<(&MenuLayout, &MenuParts, &mut MenuSync)>,
    work: &mut MessageWriter<SyncWork>,
) {
    let Some(open) = viewers.get(slot.holder).ok().and_then(Menus::open) else {
        return;
    };
    let Ok((layout, parts, mut sync)) = menus.get_mut(open) else {
        return;
    };
    let menu = MenuSlots { layout, parts };
    for entry in (0..menu.layout.len()).filter(|&entry| menu.slot(entry) == Some(slot)) {
        if let Some(view) = sync
            .view_mut()
            .entry_mut(ViewSlot::Menu(usize::from(entry)))
        {
            *view = SlotView::Unknown;
            work.write(SyncWork::Entry {
                menu: open,
                entry: Entry::Menu(entry),
            });
        }
    }
}
