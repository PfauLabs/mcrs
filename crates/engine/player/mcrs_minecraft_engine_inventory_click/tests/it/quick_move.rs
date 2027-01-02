use bevy_ecs::system::RunSystemOnce;
use mcrs_minecraft_container_click::Click;
use mcrs_minecraft_container_click::ClickKind;
use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_engine_inventory_click::MenuClicks;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_inventory_menu::MenuEntry;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_inventory_transaction::Op;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;

use crate::drag::Fixture;
use crate::drag::open_inventory;
use crate::drag::request;
use crate::drag::table;

const BLOCK: Kind = Kind(0);
const HELMET: Kind = Kind(1);
const SHIELD: Kind = Kind(2);

fn moved_to(kind: Kind, from: u16, occupied: &[u16]) -> Vec<u16> {
    let table = table(&[
        r#"{"minecraft:max_stack_size": 64}"#,
        r#"{"minecraft:max_stack_size": 1, "minecraft:equippable": {"slot": "head"}}"#,
        r#"{"minecraft:max_stack_size": 1, "minecraft:equippable": {"slot": "offhand"}}"#,
    ]);
    let inventory_index = |entry: u16| MenuLayout::INVENTORY.entry(entry).unwrap().index;
    let stack = |kind| ItemStack::new(kind, Count::new(1).unwrap());
    let moved = (inventory_index(from), stack(kind));
    let blocks = occupied
        .iter()
        .map(|&entry| (inventory_index(entry), stack(BLOCK)));
    let Fixture {
        mut app,
        viewer,
        clicker,
        id,
    } = open_inventory(table, None, std::iter::once(moved).chain(blocks));
    let click = Click {
        kind: ClickKind::QuickMove,
        button: 0,
        clicked: Clicked::Entry(from),
    };
    let request = app
        .world_mut()
        .run_system_once(move |mut clicks: MenuClicks| {
            let planned = clicks.plan(viewer, click, clicker, None).unwrap();
            request(planned, id)
        })
        .unwrap();
    let entry_of = |slot: SlotRef| {
        assert_eq!(slot.holder, viewer, "a quick move stays in the inventory");
        let entry = MenuEntry {
            part: 0,
            index: slot.index,
        };
        let layout = MenuLayout::INVENTORY;
        layout
            .indices()
            .find(|&index| layout.entry(index) == Some(entry))
            .unwrap()
    };
    request
        .ops()
        .filter_map(|op| match op {
            Op::Split { to, .. } | Op::Merge { to, .. } => Some(entry_of(to)),
            Op::Swap { left, right } => Some(entry_of(left).max(entry_of(right))),
            Op::Set { .. } | Op::Drop { .. } => None,
        })
        .collect()
}

#[test]
fn inv_mnu_004_a_worn_stack_takes_the_route_of_its_equippable_slot() {
    let cases: [(&str, Kind, u16, &[u16], &[u16]); 5] = [
        ("helmet to an empty head entry", HELMET, 9, &[], &[5]),
        ("helmet from the hotbar", HELMET, 36, &[], &[5]),
        ("helmet with the head entry full", HELMET, 9, &[5], &[36]),
        ("offhand stack to the off hand", SHIELD, 9, &[], &[45]),
        ("block without equippable", BLOCK, 9, &[], &[36]),
    ];
    for (name, kind, from, occupied, expected) in cases {
        assert_eq!(moved_to(kind, from, occupied), expected, "{name}");
    }
}
