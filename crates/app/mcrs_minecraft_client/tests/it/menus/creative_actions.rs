use bevy::prelude::*;
use mcrs_minecraft_client_local_server::test_support::ServerAnswers;
use mcrs_minecraft_client_local_server::test_support::player_slot;
use mcrs_minecraft_client_local_server::test_support::received_creative_slots;
use mcrs_minecraft_client_local_server::test_support::record_creative_slots;
use mcrs_minecraft_client_local_server::test_support::round_trip;
use mcrs_minecraft_container_click::Click;
use mcrs_minecraft_container_click::ClickKind;
use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_inventory_input::CreativeArea;
use mcrs_minecraft_inventory_input::CreativeClick;
use mcrs_minecraft_inventory_input::GridSlotAccess;
use mcrs_minecraft_inventory_input::HotbarSlotWrite;
use mcrs_minecraft_inventory_input::MenuAction;
use mcrs_minecraft_inventory_input::MenuInput;
use mcrs_minecraft_item_stack::CreativeSlotLock;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedValue;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::local_world::{self, ENTRIES, LocalWorld};
use crate::stacks::AGREED;
use crate::stacks::Item;
use crate::stacks::Stack;
use crate::stacks::cursor;
use crate::stacks::held;
use crate::stacks::item_of;
use crate::stacks::stack_at;
use crate::stacks::value;

#[derive(Clone, Copy, Debug)]
enum Area {
    Grid(Option<Stack>),
    DisabledGrid(Item),
    LockedGrid(Item),
    UnencodableGrid(Item),
    Hotbar,
    Inventory,
    Destroy,
}

#[derive(Clone, Copy, Debug)]
struct Action {
    area: Area,
    kind: ClickKind,
    button: u8,
    clicked: Clicked,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    entry: u16,
    stack: Option<Stack>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sent {
    slot: i16,
    stack: Option<Stack>,
}

struct Row {
    name: &'static str,
    game_mode: GameMode,
    actions: &'static [Action],
    sent: &'static [Sent],
    entries: &'static [Entry],
    cursor: Option<Stack>,
}

const fn grid(item: Item, kind: ClickKind, button: u8) -> Action {
    Action {
        area: Area::Grid(held(item, 1)),
        kind,
        button,
        clicked: Clicked::Outside,
    }
}

const fn saved_grid(item: Item, count: u8, kind: ClickKind, button: u8) -> Action {
    Action {
        area: Area::Grid(held(item, count)),
        kind,
        button,
        clicked: Clicked::Outside,
    }
}

const fn empty_grid(kind: ClickKind, button: u8) -> Action {
    Action {
        area: Area::Grid(None),
        kind,
        button,
        clicked: Clicked::Outside,
    }
}

const fn outside(button: u8) -> Action {
    Action {
        area: Area::Inventory,
        kind: ClickKind::PickUp,
        button,
        clicked: Clicked::Outside,
    }
}

const fn sent(slot: i16, item: Item, count: u8) -> Sent {
    Sent {
        slot,
        stack: held(item, count),
    }
}

const fn sent_empty(slot: i16) -> Sent {
    Sent { slot, stack: None }
}

const fn on(area: Area, kind: ClickKind, entry: u16) -> Action {
    Action {
        area,
        kind,
        button: 0,
        clicked: Clicked::Entry(entry),
    }
}

const fn hotbar_drag(button: u8, clicked: Clicked) -> Action {
    Action {
        area: Area::Hotbar,
        kind: ClickKind::Drag,
        button,
        clicked,
    }
}

const fn at(entry: u16, item: Item, count: u8) -> Entry {
    Entry {
        entry,
        stack: held(item, count),
    }
}

const fn empty(entry: u16) -> Entry {
    Entry { entry, stack: None }
}

const ROWS: &[Row] = &[
    Row {
        name: "a full stack from the grid into the hotbar",
        game_mode: GameMode::Creative,
        actions: &[
            grid(Item::Stone, ClickKind::QuickMove, 0),
            on(Area::Hotbar, ClickKind::PickUp, 36),
        ],
        sent: &[sent(36, Item::Stone, 64)],
        entries: &[at(36, Item::Stone, 64)],
        cursor: None,
    },
    Row {
        name: "take one from the grid",
        game_mode: GameMode::Creative,
        actions: &[grid(Item::Dirt, ClickKind::PickUp, 0)],
        sent: &[],
        entries: &[],
        cursor: held(Item::Dirt, 1),
    },
    Row {
        name: "a grid click on a stack with the slot lock has no result",
        game_mode: GameMode::Creative,
        actions: &[Action {
            area: Area::LockedGrid(Item::Stone),
            kind: ClickKind::PickUp,
            button: 0,
            clicked: Clicked::Outside,
        }],
        sent: &[],
        entries: &[],
        cursor: held(Item::Dirt, 1),
    },
    Row {
        name: "every grid click on a disabled-feature stack has no result",
        game_mode: GameMode::Creative,
        actions: &[
            Action {
                area: Area::DisabledGrid(Item::Stone),
                kind: ClickKind::PickUp,
                button: 0,
                clicked: Clicked::Outside,
            },
            Action {
                area: Area::DisabledGrid(Item::Stone),
                kind: ClickKind::PickUp,
                button: 1,
                clicked: Clicked::Outside,
            },
            Action {
                area: Area::DisabledGrid(Item::Stone),
                kind: ClickKind::QuickMove,
                button: 0,
                clicked: Clicked::Outside,
            },
            Action {
                area: Area::DisabledGrid(Item::Stone),
                kind: ClickKind::Clone,
                button: 2,
                clicked: Clicked::Outside,
            },
            Action {
                area: Area::DisabledGrid(Item::Stone),
                kind: ClickKind::Throw,
                button: 0,
                clicked: Clicked::Outside,
            },
            Action {
                area: Area::DisabledGrid(Item::Stone),
                kind: ClickKind::Throw,
                button: 1,
                clicked: Clicked::Outside,
            },
            Action {
                area: Area::DisabledGrid(Item::Stone),
                kind: ClickKind::Swap,
                button: 0,
                clicked: Clicked::Outside,
            },
        ],
        sent: &[],
        entries: &[],
        cursor: held(Item::Dirt, 1),
    },
    Row {
        name: "put it down in the inventory",
        game_mode: GameMode::Creative,
        actions: &[on(Area::Inventory, ClickKind::PickUp, 9)],
        sent: &[sent(9, Item::Dirt, 1)],
        entries: &[at(9, Item::Dirt, 1)],
        cursor: None,
    },
    Row {
        name: "clone from the grid",
        game_mode: GameMode::Creative,
        actions: &[
            grid(Item::Dirt, ClickKind::Clone, 2),
            on(Area::Hotbar, ClickKind::PickUp, 37),
        ],
        sent: &[sent(37, Item::Dirt, 64)],
        entries: &[at(37, Item::Dirt, 64)],
        cursor: None,
    },
    Row {
        name: "a grid click with another stack deletes the cursor",
        game_mode: GameMode::Creative,
        actions: &[
            grid(Item::Stone, ClickKind::PickUp, 0),
            grid(Item::Dirt, ClickKind::PickUp, 0),
        ],
        sent: &[],
        entries: &[],
        cursor: None,
    },
    Row {
        name: "a quick move on the hotbar row deletes the stack",
        game_mode: GameMode::Creative,
        actions: &[on(Area::Hotbar, ClickKind::QuickMove, 36)],
        sent: &[sent_empty(36)],
        entries: &[empty(36)],
        cursor: None,
    },
    Row {
        name: "a quick move on the hotbar row over a non-hotbar entry changes nothing",
        game_mode: GameMode::Creative,
        actions: &[on(Area::Hotbar, ClickKind::QuickMove, 9)],
        sent: &[],
        entries: &[],
        cursor: None,
    },
    Row {
        name: "survival refuses each creative action",
        game_mode: GameMode::Survival,
        actions: &[
            grid(Item::Stone, ClickKind::Clone, 2),
            on(Area::Hotbar, ClickKind::QuickMove, 37),
        ],
        sent: &[],
        entries: &[],
        cursor: None,
    },
    Row {
        name: "a quick move on the destroy slot empties the inventory menu",
        game_mode: GameMode::Creative,
        actions: &[on(Area::Destroy, ClickKind::QuickMove, 0)],
        sent: &[sent_empty(9), sent_empty(37)],
        entries: &[empty(9), empty(37)],
        cursor: None,
    },
    Row {
        name: "a click outside drops the cursor",
        game_mode: GameMode::Creative,
        actions: &[grid(Item::Stone, ClickKind::QuickMove, 0), outside(0)],
        sent: &[sent(-1, Item::Stone, 64)],
        entries: &[],
        cursor: None,
    },
    Row {
        name: "a right click on an empty grid slot deletes one item",
        game_mode: GameMode::Creative,
        actions: &[
            grid(Item::Stone, ClickKind::QuickMove, 0),
            empty_grid(ClickKind::PickUp, 1),
        ],
        sent: &[],
        entries: &[],
        cursor: held(Item::Stone, 63),
    },
    Row {
        name: "the swap key and a left click on an empty grid slot",
        game_mode: GameMode::Creative,
        actions: &[
            empty_grid(ClickKind::Swap, 0),
            empty_grid(ClickKind::PickUp, 0),
        ],
        sent: &[],
        entries: &[],
        cursor: None,
    },
    Row {
        name: "a click outside with each button",
        game_mode: GameMode::Creative,
        actions: &[
            grid(Item::Stone, ClickKind::QuickMove, 0),
            outside(1),
            outside(0),
        ],
        sent: &[sent(-1, Item::Stone, 1), sent(-1, Item::Stone, 63)],
        entries: &[],
        cursor: None,
    },
    Row {
        name: "a throw from a grid slot",
        game_mode: GameMode::Creative,
        actions: &[
            grid(Item::Dirt, ClickKind::Throw, 0),
            grid(Item::Dirt, ClickKind::Throw, 1),
        ],
        sent: &[sent(-1, Item::Dirt, 1), sent(-1, Item::Dirt, 64)],
        entries: &[],
        cursor: None,
    },
    Row {
        name: "the swap key over a grid stack",
        game_mode: GameMode::Creative,
        actions: &[
            grid(Item::Stone, ClickKind::Swap, 2),
            grid(Item::Dirt, ClickKind::Swap, 40),
        ],
        sent: &[sent(38, Item::Stone, 64), sent(45, Item::Dirt, 64)],
        entries: &[at(38, Item::Stone, 64), at(45, Item::Dirt, 64)],
        cursor: None,
    },
    Row {
        name: "a throw from the hotbar row",
        game_mode: GameMode::Creative,
        actions: &[on(Area::Hotbar, ClickKind::Throw, 38)],
        sent: &[sent(-1, Item::Stone, 1), sent(38, Item::Stone, 63)],
        entries: &[at(38, Item::Stone, 63)],
        cursor: None,
    },
    Row {
        name: "a stack with no wire form does not leave the cursor for a slot",
        game_mode: GameMode::Creative,
        actions: &[
            Action {
                area: Area::UnencodableGrid(Item::Dirt),
                kind: ClickKind::PickUp,
                button: 0,
                clicked: Clicked::Outside,
            },
            on(Area::Inventory, ClickKind::PickUp, 10),
            on(Area::Hotbar, ClickKind::PickUp, 39),
            on(Area::Destroy, ClickKind::PickUp, 0),
        ],
        sent: &[],
        entries: &[],
        cursor: None,
    },
    Row {
        name: "an enchanted book from the grid into the hotbar",
        game_mode: GameMode::Creative,
        actions: &[
            grid(Item::EnchantedBook, ClickKind::QuickMove, 0),
            on(Area::Hotbar, ClickKind::PickUp, 39),
        ],
        sent: &[sent(39, Item::EnchantedBook, 1)],
        entries: &[at(39, Item::EnchantedBook, 1)],
        cursor: None,
    },
    Row {
        name: "a drag on the hotbar row gives items only to the hotbar row",
        game_mode: GameMode::Creative,
        actions: &[
            grid(Item::Stone, ClickKind::QuickMove, 0),
            hotbar_drag(0, Clicked::Outside),
            hotbar_drag(1, Clicked::Entry(10)),
            hotbar_drag(1, Clicked::Entry(36)),
            hotbar_drag(1, Clicked::Entry(37)),
            hotbar_drag(2, Clicked::Outside),
        ],
        sent: &[sent(36, Item::Stone, 32), sent(37, Item::Stone, 32)],
        entries: &[at(36, Item::Stone, 32), at(37, Item::Stone, 32)],
        cursor: None,
    },
    Row {
        name: "a saved stack click keeps its count on left click and uses max or throw counts otherwise",
        game_mode: GameMode::Creative,
        actions: &[saved_grid(Item::Stone, 37, ClickKind::PickUp, 0)],
        sent: &[],
        entries: &[],
        cursor: held(Item::Stone, 37),
    },
    Row {
        name: "a saved stack shift click and throw follow CCI-CLK-001",
        game_mode: GameMode::Creative,
        actions: &[
            saved_grid(Item::Stone, 37, ClickKind::QuickMove, 0),
            saved_grid(Item::Stone, 37, ClickKind::Throw, 0),
            saved_grid(Item::Stone, 37, ClickKind::Throw, 1),
        ],
        sent: &[sent(-1, Item::Stone, 1), sent(-1, Item::Stone, 64)],
        entries: &[],
        cursor: held(Item::Stone, 64),
    },
    Row {
        name: "a middle click on a disabled-feature stack with empty cursor has no result",
        game_mode: GameMode::Creative,
        actions: &[
            empty_grid(ClickKind::PickUp, 0),
            Action {
                area: Area::DisabledGrid(Item::Stone),
                kind: ClickKind::Clone,
                button: 2,
                clicked: Clicked::Outside,
            },
        ],
        sent: &[],
        entries: &[],
        cursor: None,
    },
    Row {
        name: "a middle click on a saved stack with empty cursor clones a full stack",
        game_mode: GameMode::Creative,
        actions: &[
            empty_grid(ClickKind::PickUp, 0),
            saved_grid(Item::Stone, 37, ClickKind::Clone, 2),
        ],
        sent: &[],
        entries: &[],
        cursor: held(Item::Stone, 64),
    },
];

#[test]
fn each_creative_action_leaves_the_client_and_the_server_with_the_same_stacks() {
    let mut world = LocalWorld::join(
        "creative-actions",
        local_world::discard_thrown_items,
        record_creative_slots,
    );
    let viewer = world.viewer;

    let mut expected: Vec<Option<Stack>> = ENTRIES.map(|_| None).collect();
    for row in ROWS {
        world.switch_game_mode(row.game_mode);
        *world.app.world_mut().resource_mut::<ServerAnswers>() = ServerAnswers::default();
        received_creative_slots(world.app.world_mut()).unwrap();
        for action in row.actions {
            let input = MenuInput {
                viewer,
                action: MenuAction::Creative(creative_click(world.app.world(), action)),
            };
            world.app.world_mut().write_message(input);
        }
        world.app.update();
        round_trip(&mut world.app).unwrap();

        assert_eq!(
            *world.app.world().resource::<ServerAnswers>(),
            AGREED,
            "{}: the packets of the server in answer",
            row.name
        );
        let received: Vec<Sent> = received_creative_slots(world.app.world_mut())
            .unwrap()
            .into_iter()
            .map(|received| Sent {
                slot: received.slot,
                stack: stack_of(world.app.world(), received.stack.as_ref()),
            })
            .collect();
        assert_eq!(
            received, row.sent,
            "{}: the creative slots that the server receives",
            row.name
        );
        for entry in row.entries {
            expected[usize::from(entry.entry - ENTRIES.start())] = entry.stack;
        }
        let entries: Vec<Option<Stack>> = ENTRIES
            .map(|entry| stack_at(world.app.world(), viewer, player_slot(entry).unwrap()))
            .collect();
        assert_eq!(entries, expected, "{}: the entries 9 to 45", row.name);
        assert_eq!(
            cursor(world.app.world(), viewer),
            row.cursor,
            "{}: the cursor",
            row.name
        );
        if row.cursor.is_none() && row.game_mode == GameMode::Creative {
            assert_server_holds(&mut world, row);
        }
    }

    world.leave();
}

fn apply_hotbar_load(world: &mut LocalWorld, writes: [HotbarSlotWrite; 9]) -> Vec<Sent> {
    *world.app.world_mut().resource_mut::<ServerAnswers>() = ServerAnswers::default();
    world.app.world_mut().write_message(MenuInput {
        viewer: world.viewer,
        action: MenuAction::LoadCreativeHotbar(Box::new(writes)),
    });
    world.app.update();
    round_trip(&mut world.app).unwrap();
    assert_eq!(*world.app.world().resource::<ServerAnswers>(), AGREED);
    received_creative_slots(world.app.world_mut())
        .unwrap()
        .into_iter()
        .map(|received| Sent {
            slot: received.slot,
            stack: stack_of(world.app.world(), received.stack.as_ref()),
        })
        .collect()
}

fn hotbar_stacks(world: &LocalWorld) -> Vec<Option<Stack>> {
    (36..=44)
        .map(|entry| stack_at(world.app.world(), world.viewer, player_slot(entry).unwrap()))
        .collect()
}

#[test]
fn load_creative_hotbar_updates_hotbar_skips_disabled_slots_and_clears_without_papers() {
    let mut world = LocalWorld::join(
        "creative-hotbar-load",
        local_world::discard_thrown_items,
        record_creative_slots,
    );
    world.switch_game_mode(GameMode::Creative);
    received_creative_slots(world.app.world_mut()).unwrap();

    let stone37 = value(world.app.world(), held(Item::Stone, 37));
    let dirt5 = value(world.app.world(), held(Item::Dirt, 5));
    let load_mixed: [HotbarSlotWrite; 9] = [
        HotbarSlotWrite::Set(stone37),
        HotbarSlotWrite::Set(None),
        HotbarSlotWrite::Set(dirt5),
        HotbarSlotWrite::Set(None),
        HotbarSlotWrite::Set(None),
        HotbarSlotWrite::Set(None),
        HotbarSlotWrite::Set(None),
        HotbarSlotWrite::Set(None),
        HotbarSlotWrite::Set(None),
    ];
    assert_eq!(
        apply_hotbar_load(&mut world, load_mixed),
        [
            sent(36, Item::Stone, 37),
            sent_empty(37),
            sent(38, Item::Dirt, 5),
            sent_empty(39),
            sent_empty(40),
            sent_empty(41),
            sent_empty(42),
            sent_empty(43),
            sent_empty(44),
        ]
    );

    let skip_slot_zero: [HotbarSlotWrite; 9] = [
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Set(value(world.app.world(), held(Item::Dirt, 9))),
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
    ];
    assert_eq!(
        apply_hotbar_load(&mut world, skip_slot_zero),
        [sent(37, Item::Dirt, 9)]
    );
    assert_eq!(
        hotbar_stacks(&world),
        [
            held(Item::Stone, 37),
            held(Item::Dirt, 9),
            held(Item::Dirt, 5),
            None,
            None,
            None,
            None,
            None,
            None,
        ]
    );

    let all_empty: [HotbarSlotWrite; 9] = core::array::from_fn(|_| HotbarSlotWrite::Set(None));
    assert_eq!(
        apply_hotbar_load(&mut world, all_empty),
        (36..=44).map(sent_empty).collect::<Vec<_>>()
    );
    assert_eq!(hotbar_stacks(&world), [None; 9]);

    world.leave();
}

fn assert_server_holds(world: &mut LocalWorld, row: &Row) {
    let viewer = world.viewer;
    world.switch_game_mode(GameMode::Survival);
    *world.app.world_mut().resource_mut::<ServerAnswers>() = ServerAnswers::default();
    for entry in row.entries {
        let pick_up = Click {
            kind: ClickKind::PickUp,
            button: 0,
            clicked: Clicked::Entry(entry.entry),
        };
        for _ in 0..2 {
            world.app.world_mut().write_message(MenuInput {
                viewer,
                action: MenuAction::Click(pick_up),
            });
        }
    }
    world.app.update();
    round_trip(&mut world.app).unwrap();
    assert_eq!(
        *world.app.world().resource::<ServerAnswers>(),
        AGREED,
        "{}: the server holds the stacks of the client",
        row.name
    );
    world.switch_game_mode(GameMode::Creative);
}

fn creative_click(world: &World, action: &Action) -> CreativeClick {
    let area = match action.area {
        Area::Grid(stack) => CreativeArea::Grid(value(world, stack), GridSlotAccess::Open),
        Area::DisabledGrid(item) => {
            CreativeArea::Grid(value(world, held(item, 1)), GridSlotAccess::Disabled)
        }
        Area::LockedGrid(item) => CreativeArea::Grid(
            value(world, held(item, 1)).map(|stack| slot_locked(world, stack)),
            GridSlotAccess::Open,
        ),
        Area::UnencodableGrid(item) => CreativeArea::Grid(
            value(world, held(item, 1)).map(|stack| saved_value_only(world, stack)),
            GridSlotAccess::Open,
        ),
        Area::Hotbar => CreativeArea::Hotbar,
        Area::Inventory => CreativeArea::Inventory,
        Area::Destroy => CreativeArea::Destroy,
    };
    CreativeClick {
        area,
        click: Click {
            kind: action.kind,
            button: action.button,
            clicked: action.clicked,
        },
    }
}

fn stack_of(world: &World, stack: Option<&ItemStack>) -> Option<Stack> {
    let stack = stack?;
    let read = Stack {
        item: item_of(world, stack.kind()),
        count: stack.count().get(),
    };
    assert_eq!(value(world, Some(read)).as_ref(), Some(stack), "{read:?}");
    Some(read)
}

fn saved_value_only(world: &World, stack: ItemStack) -> ItemStack {
    let template = stack
        .into_template()
        .with_entry(PatchEntry::Unknown(UndecodedValue {
            name: ResourceLocationBuf::minecraft("writable_book_content").unwrap(),
            bytes: Box::new([]),
        }));
    ItemStack::normalize(template, world.resource::<ItemTable>())
}

fn slot_locked(world: &World, stack: ItemStack) -> ItemStack {
    let template = stack
        .into_template()
        .with_entry(CreativeSlotLock::patch_entry());
    ItemStack::normalize(template, world.resource::<ItemTable>())
}
