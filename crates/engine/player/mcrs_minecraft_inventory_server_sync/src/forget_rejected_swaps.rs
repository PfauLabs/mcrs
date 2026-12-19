use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_item_commit::InventoryRequests;
use mcrs_minecraft_engine_item_commit::RequestResult;
use mcrs_minecraft_engine_item_request::RequestPurpose;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_inventory_client_view::SlotView;
use mcrs_minecraft_inventory_client_view::ViewSlot;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_inventory_server::MenuSlots;

use crate::menu_sync::MenuSync;
use crate::sync_work::Entry;
use crate::sync_work::SyncWork;

pub(crate) fn forget_rejected_swaps(
    mut results: MessageReader<RequestResult>,
    requests: Option<Res<InventoryRequests>>,
    players: Query<(&Selected, &Menus)>,
    mut menus: Query<(&MenuLayout, &MenuParts, &mut MenuSync)>,
    mut work: MessageWriter<SyncWork>,
) {
    let source = requests.map(|requests| requests.source);
    for result in results.read() {
        if Some(result.id.source) != source
            || result.id.serial != RequestPurpose::HandSwap.serial()
            || result.outcome.is_ok()
        {
            continue;
        }
        let player = result.holder;
        let Ok((selected, player_menus)) = players.get(player) else {
            continue;
        };
        let Some(open) = player_menus.open() else {
            continue;
        };
        let Ok((layout, parts, mut sync)) = menus.get_mut(open) else {
            continue;
        };
        let menu = MenuSlots { layout, parts };
        for index in [u16::from(selected.0), OFF_HAND] {
            let slot = SlotRef {
                holder: player,
                index,
            };
            for entry in 0..layout.len() {
                if menu.slot(entry) != Some(slot) {
                    continue;
                }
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
    }
}
