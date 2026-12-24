use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::input::{ButtonState, InputPlugin};
use bevy::prelude::*;
use bevy::window::{CursorMoved, CursorOptions, PrimaryWindow};
use mcrs_minecraft_client_local_server::test_support;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_container_click::{Click, ClickKind, Clicked};
use mcrs_minecraft_creative_geometry::{CreativeGeometry, CreativeHit, CreativeTab, VisibleTabs};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_game_mode::{Abilities, GameMode};
use mcrs_minecraft_gui_container::inventory_clicks::InventoryClicksPlugin;
use mcrs_minecraft_gui_container::menu_screen_kind::MenuScreenKind;
use mcrs_minecraft_gui_creative::creative_screen_plugin::CreativeScreenPlugin;
use mcrs_minecraft_gui_creative::creative_screen_state::CreativeScreenState;
use mcrs_minecraft_gui_creative::creative_tab_content::CreativeTabContent;
use mcrs_minecraft_gui_fixtures::gui_test_assets::corpus_language;
use mcrs_minecraft_gui_scene::{GuiConfig, GuiPointerPlugin};
use mcrs_minecraft_gui_screen::GuiScreenPlugin;
use mcrs_minecraft_inventory_input::{CreativeArea, CreativeClick, MenuAction, MenuInput};
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetCursorItem;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::local_world::{self, InventoryScreen, LocalWorld};
use crate::stacks::{self, AGREED, Entry, Item, Stack};

const GUI_SCALE: u32 = 2;
const GUI_WIDTH: i32 = 640;
const GUI_HEIGHT: i32 = 360;
const ITEMS_TAB: usize = 0;
const SCROLL_BAR_X: i32 = 181;
const SCROLL_BAR_START: i32 = 20;
const THUMB_TOP_END: i32 = 25;
const THUMB_BOTTOM_END: i32 = 122;
const SCROLL_BAR_LAST_ROW: i32 = 129;
const NATURAL_BLOCKS_TAB: usize = 2;
const SEARCH_TAB: usize = 6;
const INVENTORY_TAB: usize = 13;
const DIRT_SLOT: u16 = 4;
const STONE_SLOT: u16 = 28;
const DESTROY_SLOT_ENTRY: u16 = 46;
const LEFT: MouseButton = MouseButton::Left;
const MIDDLE: MouseButton = MouseButton::Middle;
const SHIFT: KeyCode = KeyCode::ShiftLeft;

#[derive(Clone, Copy, Debug)]
enum Pointer {
    Tab(usize),
    Grid(u16),
    Hotbar(u16),
    Inventory(u16),
    Destroy,
    ScrollBar(i32),
    SearchBox,
    Outside,
}

#[derive(Clone, Copy, Debug)]
enum Event {
    Move(Pointer),
    Press(MouseButton),
    Release(MouseButton),
    Key(KeyCode),
    Lift(KeyCode),
    Wheel(f32),
    Creative(CreativeFlag),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CreativeFlag {
    On,
    Off,
}

#[derive(Clone, Copy, Debug)]
enum Scroll {
    Offset(f64),
    FirstShown(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Area {
    Grid(Option<Stack>),
    Hotbar,
    Inventory,
    Destroy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sent {
    area: Area,
    click: Click,
}

#[derive(Resource, Default)]
struct SentActions(Vec<MenuAction>);

#[derive(Resource, Default)]
struct JustPressed(Vec<KeyCode>);

struct Row {
    name: &'static str,
    tab: usize,
    given: &'static [Entry],
    given_cursor: Option<Stack>,
    server_cursor: Option<Stack>,
    frames: &'static [&'static [Event]],
    sent: &'static [Sent],
    selected: usize,
    screen: Option<MenuScreenKind>,
    entries: &'static [Entry],
    cursor: Option<Stack>,
    scroll: Scroll,
    search: &'static str,
    shown_ids_contain: Option<&'static str>,
    just_pressed: Option<&'static [KeyCode]>,
}

const fn row(name: &'static str, tab: usize) -> Row {
    Row {
        name,
        tab,
        given: &[],
        given_cursor: None,
        server_cursor: None,
        frames: &[],
        sent: &[],
        selected: tab,
        screen: Some(MenuScreenKind::Creative),
        entries: &[],
        cursor: None,
        scroll: Scroll::Offset(0.0),
        search: "",
        shown_ids_contain: None,
        just_pressed: None,
    }
}

const fn sent(area: Area, kind: ClickKind, button: u8, clicked: Clicked) -> Sent {
    Sent {
        area,
        click: stacks::click(kind, button, clicked),
    }
}

const fn over(pointer: Pointer) -> Event {
    Event::Move(pointer)
}

const TYPE_STONE: &[Event] = &[
    Event::Key(KeyCode::KeyS),
    Event::Key(KeyCode::KeyT),
    Event::Key(KeyCode::KeyO),
    Event::Key(KeyCode::KeyN),
    Event::Key(KeyCode::KeyE),
];

const ROWS: &[Row] = &[
    Row {
        frames: &[
            &[over(Pointer::Tab(NATURAL_BLOCKS_TAB)), Event::Press(LEFT)],
            &[Event::Release(LEFT)],
        ],
        selected: NATURAL_BLOCKS_TAB,
        ..row("a release on a tab selects it", ITEMS_TAB)
    },
    Row {
        frames: &[
            &[over(Pointer::Grid(DIRT_SLOT)), Event::Press(MIDDLE)],
            &[Event::Release(MIDDLE)],
        ],
        sent: &[sent(
            Area::Grid(stacks::held(Item::Dirt, 1)),
            ClickKind::Clone,
            2,
            Clicked::Entry(DIRT_SLOT),
        )],
        cursor: stacks::held(Item::Dirt, 64),
        ..row(
            "the middle button takes a full stack from the grid",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        frames: &[
            &[over(Pointer::Grid(STONE_SLOT)), Event::Press(LEFT)],
            &[Event::Release(LEFT)],
        ],
        sent: &[sent(
            Area::Grid(stacks::held(Item::Stone, 1)),
            ClickKind::PickUp,
            0,
            Clicked::Entry(STONE_SLOT),
        )],
        cursor: stacks::held(Item::Stone, 1),
        ..row(
            "a left press takes one item from the grid",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given_cursor: stacks::held(Item::Stone, 64),
        frames: &[&[
            over(Pointer::Hotbar(0)),
            Event::Press(LEFT),
            Event::Release(LEFT),
        ]],
        sent: &[sent(Area::Hotbar, ClickKind::PickUp, 0, Clicked::Entry(36))],
        entries: &[stacks::at(36, Item::Stone, 64)],
        ..row(
            "a release over the hotbar row puts the cursor stack down",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given: &[stacks::at(37, Item::Dirt, 5)],
        frames: &[
            &[over(Pointer::Hotbar(1)), Event::Press(MIDDLE)],
            &[Event::Release(MIDDLE)],
        ],
        sent: &[sent(Area::Hotbar, ClickKind::Clone, 2, Clicked::Entry(37))],
        cursor: stacks::held(Item::Dirt, 64),
        ..row(
            "the middle button clones a hotbar stack",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given: &[
            stacks::at(9, Item::Stone, 10),
            stacks::at(36, Item::Dirt, 3),
        ],
        frames: &[
            &[
                Event::Key(SHIFT),
                over(Pointer::Destroy),
                Event::Press(LEFT),
            ],
            &[Event::Release(LEFT)],
        ],
        sent: &[sent(
            Area::Destroy,
            ClickKind::QuickMove,
            0,
            Clicked::Entry(DESTROY_SLOT_ENTRY),
        )],
        entries: &[stacks::empty(9), stacks::empty(36)],
        ..row(
            "a shift click on the destroy slot empties the inventory",
            INVENTORY_TAB,
        )
    },
    Row {
        given_cursor: stacks::held(Item::Dirt, 3),
        frames: &[&[
            over(Pointer::Outside),
            Event::Press(LEFT),
            Event::Release(LEFT),
        ]],
        sent: &[sent(
            Area::Inventory,
            ClickKind::PickUp,
            0,
            Clicked::Outside,
        )],
        ..row(
            "a release outside the screen drops the cursor stack",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given: &[stacks::at(38, Item::Stone, 5)],
        frames: &[
            &[
                Event::Key(SHIFT),
                over(Pointer::Hotbar(2)),
                Event::Press(LEFT),
            ],
            &[Event::Release(LEFT)],
        ],
        sent: &[sent(
            Area::Hotbar,
            ClickKind::QuickMove,
            0,
            Clicked::Entry(38),
        )],
        entries: &[stacks::empty(38)],
        ..row(
            "a shift click on a hotbar stack deletes it",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        frames: &[&[over(Pointer::Grid(DIRT_SLOT)), Event::Key(KeyCode::Digit3)]],
        sent: &[sent(
            Area::Grid(stacks::held(Item::Dirt, 1)),
            ClickKind::Swap,
            2,
            Clicked::Entry(DIRT_SLOT),
        )],
        entries: &[stacks::at(38, Item::Dirt, 64)],
        ..row(
            "a number key over a grid stack puts a full stack into the hotbar",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        frames: &[&[Event::Key(KeyCode::KeyE)]],
        search: "e",
        ..row(
            "the inventory key types its character in the search tab",
            SEARCH_TAB,
        )
    },
    Row {
        frames: &[&[over(Pointer::Grid(DIRT_SLOT)), Event::Wheel(-1.0)]],
        scroll: Scroll::FirstShown(9),
        ..row(
            "one notch of the wheel moves the grid one row",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        frames: &[&[Event::Wheel(-1000.0)]],
        scroll: Scroll::Offset(1.0),
        ..row(
            "the wheel stops at the end of the content",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        frames: &[
            &[
                over(Pointer::ScrollBar(SCROLL_BAR_START)),
                Event::Press(LEFT),
            ],
            &[over(Pointer::ScrollBar(THUMB_BOTTOM_END))],
            &[Event::Release(LEFT)],
        ],
        scroll: Scroll::Offset(1.0),
        ..row(
            "a drag of the thumb to its bottom end shows the last row",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        frames: &[
            &[
                over(Pointer::ScrollBar(SCROLL_BAR_START)),
                Event::Press(LEFT),
            ],
            &[over(Pointer::ScrollBar(THUMB_BOTTOM_END))],
            &[over(Pointer::ScrollBar(THUMB_TOP_END))],
            &[Event::Release(LEFT)],
            &[over(Pointer::ScrollBar(THUMB_BOTTOM_END))],
        ],
        ..row(
            "a drag of the thumb to its top end shows the first row and the release ends the drag",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given_cursor: stacks::held(Item::Stone, 10),
        frames: &[
            &[
                over(Pointer::ScrollBar(SCROLL_BAR_LAST_ROW)),
                Event::Press(LEFT),
            ],
            &[Event::Release(LEFT)],
        ],
        cursor: stacks::held(Item::Stone, 10),
        ..row(
            "a press on the scroll bar neither moves the thumb nor clicks",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        frames: &[
            &[Event::Wheel(-3.0)],
            &[Event::Key(KeyCode::KeyD)],
            &[Event::Key(KeyCode::KeyI)],
            &[Event::Key(KeyCode::KeyA), Event::Key(KeyCode::KeyM)],
        ],
        search: "diam",
        shown_ids_contain: Some("diam"),
        ..row(
            "the typed search text keeps only the matching stacks and shows the first row",
            SEARCH_TAB,
        )
    },
    Row {
        given_cursor: stacks::held(Item::Stone, 10),
        frames: &[
            &[
                Event::Key(KeyCode::KeyD),
                Event::Key(KeyCode::KeyI),
                Event::Key(KeyCode::KeyA),
                Event::Key(KeyCode::KeyM),
            ],
            &[
                over(Pointer::ScrollBar(SCROLL_BAR_START)),
                Event::Press(LEFT),
            ],
            &[over(Pointer::ScrollBar(THUMB_BOTTOM_END))],
            &[Event::Release(LEFT)],
        ],
        cursor: stacks::held(Item::Stone, 10),
        search: "diam",
        ..row("a drag on the disabled scroll bar does nothing", SEARCH_TAB)
    },
    Row {
        frames: &[
            &[
                Event::Key(KeyCode::KeyS),
                Event::Key(KeyCode::KeyT),
                Event::Key(KeyCode::KeyO),
                Event::Key(KeyCode::KeyN),
                Event::Key(KeyCode::KeyE),
            ],
            &[over(Pointer::Grid(0)), Event::Key(KeyCode::Digit1)],
        ],
        sent: &[sent(
            Area::Grid(stacks::held(Item::Stone, 1)),
            ClickKind::Swap,
            0,
            Clicked::Entry(0),
        )],
        entries: &[stacks::at(36, Item::Stone, 64)],
        search: "stone",
        ..row(
            "a number key over a grid stack in the search tab swaps",
            SEARCH_TAB,
        )
    },
    Row {
        frames: &[&[Event::Key(KeyCode::KeyO), Event::Key(KeyCode::Escape)]],
        screen: None,
        search: "o",
        just_pressed: Some(&[KeyCode::Escape]),
        ..row(
            "the search box keeps a typed key from the key bindings",
            SEARCH_TAB,
        )
    },
    Row {
        frames: &[
            TYPE_STONE,
            &[over(Pointer::SearchBox), Event::Press(LEFT)],
            &[over(Pointer::Outside)],
            &[Event::Release(LEFT)],
            &[Event::Key(KeyCode::KeyD)],
        ],
        search: "d",
        ..row(
            "a drag from the search box selects the text it passes",
            SEARCH_TAB,
        )
    },
    Row {
        frames: &[
            TYPE_STONE,
            &[over(Pointer::SearchBox), Event::Press(LEFT)],
            &[Event::Release(LEFT)],
            &[Event::Press(LEFT)],
            &[Event::Release(LEFT)],
            &[Event::Key(KeyCode::KeyD)],
        ],
        search: "d",
        ..row(
            "a double click on the search box selects the word under the pointer",
            SEARCH_TAB,
        )
    },
    Row {
        frames: &[&[over(Pointer::Grid(0)), Event::Key(KeyCode::KeyF)]],
        search: "f",
        ..row(
            "the off-hand key types its character in the search tab",
            SEARCH_TAB,
        )
    },
    Row {
        frames: &[&[Event::Key(KeyCode::KeyT)]],
        selected: SEARCH_TAB,
        ..row(
            "the chat key selects the search tab with an empty text",
            ITEMS_TAB,
        )
    },
    Row {
        given_cursor: stacks::held(Item::Stone, 10),
        frames: &[
            &[over(Pointer::Hotbar(0)), Event::Press(LEFT)],
            &[over(Pointer::Hotbar(1))],
            &[over(Pointer::Hotbar(2))],
            &[Event::Release(LEFT)],
        ],
        sent: &[
            sent(Area::Hotbar, ClickKind::Drag, 0, Clicked::Outside),
            sent(Area::Hotbar, ClickKind::Drag, 1, Clicked::Entry(37)),
            sent(Area::Hotbar, ClickKind::Drag, 1, Clicked::Entry(38)),
            sent(Area::Hotbar, ClickKind::Drag, 2, Clicked::Outside),
        ],
        entries: &[
            stacks::at(37, Item::Stone, 5),
            stacks::at(38, Item::Stone, 5),
        ],
        ..row(
            "a left drag over the hotbar row splits the cursor stack with creative clicks",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given: &[
            stacks::at(10, Item::Stone, 10),
            stacks::at(37, Item::Stone, 5),
            stacks::at(38, Item::Stone, 3),
        ],
        frames: &[
            &[over(Pointer::Hotbar(1)), Event::Press(LEFT)],
            &[Event::Release(LEFT)],
            &[Event::Press(LEFT)],
            &[Event::Release(LEFT)],
        ],
        sent: &[
            sent(Area::Hotbar, ClickKind::PickUp, 0, Clicked::Entry(37)),
            sent(Area::Hotbar, ClickKind::PickUpAll, 0, Clicked::Entry(37)),
        ],
        entries: &[
            stacks::at(10, Item::Stone, 10),
            stacks::empty(37),
            stacks::empty(38),
        ],
        cursor: stacks::held(Item::Stone, 8),
        ..row(
            "a double click on the hotbar row of an items tab gathers only from the hotbar row",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given: &[stacks::at(38, Item::Dirt, 3)],
        frames: &[
            &[over(Pointer::Grid(DIRT_SLOT)), Event::Press(LEFT)],
            &[Event::Release(LEFT)],
            &[over(Pointer::Grid(STONE_SLOT)), Event::Press(LEFT)],
            &[over(Pointer::Hotbar(1)), Event::Release(LEFT)],
        ],
        sent: &[
            sent(
                Area::Grid(stacks::held(Item::Dirt, 1)),
                ClickKind::PickUp,
                0,
                Clicked::Entry(DIRT_SLOT),
            ),
            sent(Area::Hotbar, ClickKind::PickUp, 0, Clicked::Entry(37)),
        ],
        entries: &[stacks::at(37, Item::Dirt, 1), stacks::at(38, Item::Dirt, 3)],
        ..row(
            "two fast presses on different grid slots are not a double click",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given: &[
            stacks::at(10, Item::Stone, 10),
            stacks::at(38, Item::Stone, 5),
            stacks::at(39, Item::Stone, 3),
        ],
        given_cursor: stacks::held(Item::Dirt, 3),
        frames: &[
            &[
                Event::Key(SHIFT),
                over(Pointer::Hotbar(2)),
                Event::Press(LEFT),
            ],
            &[Event::Release(LEFT)],
            &[Event::Press(LEFT)],
            &[Event::Release(LEFT)],
        ],
        sent: &[
            sent(Area::Hotbar, ClickKind::QuickMove, 0, Clicked::Entry(38)),
            sent(Area::Hotbar, ClickKind::QuickMove, 0, Clicked::Entry(39)),
        ],
        entries: &[
            stacks::at(10, Item::Stone, 10),
            stacks::empty(38),
            stacks::empty(39),
        ],
        cursor: stacks::held(Item::Dirt, 3),
        ..row(
            "a shift double click on the hotbar row of an items tab deletes each alike hotbar stack",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given_cursor: stacks::held(Item::Stone, 10),
        frames: &[
            &[over(Pointer::Hotbar(4)), Event::Press(LEFT)],
            &[over(Pointer::Hotbar(5))],
            &[Event::Key(KeyCode::KeyT)],
            &[Event::Release(LEFT)],
        ],
        selected: SEARCH_TAB,
        cursor: stacks::held(Item::Stone, 10),
        ..row(
            "the chat key during a drag selects the search tab and the release distributes nothing",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        frames: &[
            &[over(Pointer::Grid(STONE_SLOT)), Event::Press(LEFT)],
            &[Event::Release(LEFT)],
            &[Event::Press(LEFT)],
            &[Event::Release(LEFT)],
        ],
        sent: &[
            sent(
                Area::Grid(stacks::held(Item::Stone, 1)),
                ClickKind::PickUp,
                0,
                Clicked::Entry(STONE_SLOT),
            ),
            sent(
                Area::Grid(stacks::held(Item::Stone, 1)),
                ClickKind::PickUp,
                0,
                Clicked::Entry(STONE_SLOT),
            ),
        ],
        cursor: stacks::held(Item::Stone, 2),
        ..row(
            "a double click on a grid slot takes one item at the press and one at the release",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given: &[
            stacks::at(9, Item::Stone, 10),
            stacks::at(10, Item::Stone, 10),
        ],
        given_cursor: stacks::held(Item::Dirt, 3),
        frames: &[
            &[
                Event::Key(SHIFT),
                over(Pointer::Inventory(9)),
                Event::Press(LEFT),
            ],
            &[Event::Release(LEFT)],
            &[Event::Press(LEFT)],
            &[Event::Release(LEFT)],
        ],
        sent: &[
            sent(Area::Inventory, ClickKind::QuickMove, 0, Clicked::Entry(9)),
            sent(Area::Inventory, ClickKind::QuickMove, 0, Clicked::Entry(10)),
            sent(Area::Inventory, ClickKind::QuickMove, 0, Clicked::Entry(36)),
        ],
        entries: &[
            stacks::at(9, Item::Stone, 20),
            stacks::empty(10),
            stacks::empty(36),
        ],
        cursor: stacks::held(Item::Dirt, 3),
        ..row(
            "a shift double click on an inventory stack with a carried stack moves each alike stack",
            INVENTORY_TAB,
        )
    },
    Row {
        frames: &[&[Event::Key(KeyCode::KeyT), Event::Key(KeyCode::KeyE)]],
        selected: SEARCH_TAB,
        search: "e",
        ..row(
            "a key after the chat key in one frame types its character in the search tab",
            ITEMS_TAB,
        )
    },
    Row {
        frames: &[
            &[Event::Wheel(-1.0)],
            &[Event::Creative(CreativeFlag::Off)],
            &[
                Event::Creative(CreativeFlag::On),
                over(Pointer::Grid(DIRT_SLOT)),
                Event::Press(LEFT),
            ],
            &[Event::Release(LEFT)],
        ],
        sent: &[sent(
            Area::Grid(stacks::held(Item::Dirt, 1)),
            ClickKind::PickUp,
            0,
            Clicked::Entry(DIRT_SLOT),
        )],
        cursor: stacks::held(Item::Dirt, 1),
        ..row(
            "a click in the frame that turns the creative flag on uses the opened creative screen",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given_cursor: stacks::held(Item::Stone, 5),
        frames: &[&[Event::Key(KeyCode::Escape)]],
        screen: None,
        ..row(
            "the close of the creative screen deletes the cursor stack",
            NATURAL_BLOCKS_TAB,
        )
    },
    Row {
        given_cursor: stacks::held(Item::Dirt, 3),
        server_cursor: stacks::held(Item::Stone, 5),
        cursor: stacks::held(Item::Dirt, 3),
        ..row(
            "the creative screen ignores the cursor stack of the server",
            NATURAL_BLOCKS_TAB,
        )
    },
];

fn gui_point(pointer: Pointer) -> IVec2 {
    let every_tab = CreativeTab::all().fold(VisibleTabs::always(), VisibleTabs::with);
    let geometry = CreativeGeometry::new(GUI_WIDTH, GUI_HEIGHT, CreativeTab::FIRST, every_tab);
    let window = geometry.window();
    let corner = match pointer {
        Pointer::Tab(tab) => {
            let picture = geometry.tabs().find(|picture| picture.tab.index() == tab);
            let rect = picture.unwrap().area;
            return IVec2::new(window.x, window.y)
                + IVec2::new(rect.x + rect.width / 2, rect.y + rect.height / 2);
        }
        Pointer::Outside => return IVec2::new(window.x - 10, window.y + 20),
        Pointer::ScrollBar(y) => return IVec2::new(window.x + SCROLL_BAR_X, window.y + y),
        Pointer::SearchBox => {
            let rect = geometry.search_box();
            return IVec2::new(rect.x + rect.width - 2, rect.y + 4);
        }
        Pointer::Grid(slot) => CreativeHit::GridSlot(slot).corner().unwrap(),
        Pointer::Hotbar(column) => CreativeHit::HotbarSlot(column).corner().unwrap(),
        Pointer::Inventory(entry) => CreativeHit::InventoryEntry(entry).corner().unwrap(),
        Pointer::Destroy => CreativeHit::DestroySlot.corner().unwrap(),
    };
    IVec2::new(window.x + corner.x, window.y + corner.y) + 8
}

fn typed(code: KeyCode) -> Option<&'static str> {
    [
        (KeyCode::KeyA, "a"),
        (KeyCode::KeyD, "d"),
        (KeyCode::KeyE, "e"),
        (KeyCode::KeyF, "f"),
        (KeyCode::KeyI, "i"),
        (KeyCode::KeyM, "m"),
        (KeyCode::KeyN, "n"),
        (KeyCode::KeyO, "o"),
        (KeyCode::KeyS, "s"),
        (KeyCode::KeyT, "t"),
        (KeyCode::Digit1, "1"),
        (KeyCode::Digit3, "3"),
    ]
    .into_iter()
    .find_map(|(key, text)| (key == code).then_some(text))
}

fn record_actions(mut inputs: MessageReader<MenuInput>, mut sent: ResMut<SentActions>) {
    sent.0
        .extend(inputs.read().map(|input| input.action.clone()));
}

fn record_just_pressed(keys: Res<ButtonInput<KeyCode>>, mut seen: ResMut<JustPressed>) {
    seen.0.extend(keys.get_just_pressed());
}

fn add_input(app: &mut App) {
    if !app.is_plugin_added::<InputPlugin>() {
        app.add_plugins(InputPlugin);
    }
    app.add_plugins((
        InventoryClicksPlugin,
        CreativeScreenPlugin,
        GuiPointerPlugin,
    ))
    .add_plugins(GuiScreenPlugin)
    .insert_resource(GuiConfig {
        scale: GUI_SCALE,
        ..GuiConfig::default()
    })
    .insert_resource(corpus_language().clone())
    .init_resource::<SentActions>()
    .init_resource::<JustPressed>()
    .add_systems(Update, record_just_pressed)
    .add_systems(Last, record_actions);
    app.world_mut()
        .spawn((Window::default(), CursorOptions::default(), PrimaryWindow));
}

fn play(app: &mut App, frame: &[Event]) {
    let world = app.world_mut();
    let window = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(world)
        .unwrap();
    for &event in frame {
        let key = |key_code, state| KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: (state == ButtonState::Pressed)
                .then(|| typed(key_code))
                .flatten()
                .map(Into::into),
            repeat: false,
            window,
        };
        let mouse = |button, state| MouseButtonInput {
            button,
            state,
            window,
        };
        match event {
            Event::Move(pointer) => {
                let at = gui_point(pointer).as_dvec2() + 1.0 / f64::from(GUI_SCALE);
                let scale_factor = world
                    .get::<Window>(window)
                    .map_or(1.0, Window::scale_factor);
                world.write_message(CursorMoved {
                    window,
                    position: (at * f64::from(GUI_SCALE) / f64::from(scale_factor)).as_vec2(),
                    delta: None,
                });
            }
            Event::Press(button) => {
                world.write_message(mouse(button, ButtonState::Pressed));
            }
            Event::Release(button) => {
                world.write_message(mouse(button, ButtonState::Released));
            }
            Event::Key(code) => {
                world.write_message(key(code, ButtonState::Pressed));
            }
            Event::Lift(code) => {
                world.write_message(key(code, ButtonState::Released));
            }
            Event::Wheel(y) => {
                world.write_message(MouseWheel {
                    unit: MouseScrollUnit::Line,
                    x: 0.0,
                    y,
                    window,
                    phase: TouchPhase::Moved,
                });
            }
            Event::Creative(flag) => {
                let mut abilities = world
                    .query_filtered::<&mut Abilities, With<LocalPlayer>>()
                    .single_mut(world)
                    .unwrap();
                abilities.instant_build = flag == CreativeFlag::On;
            }
        }
    }
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
}

fn pick_up(world: &mut LocalWorld, entry: u16) {
    let viewer = world.viewer;
    world.app.world_mut().write_message(MenuInput {
        viewer,
        action: MenuAction::Click(stacks::click(ClickKind::PickUp, 0, Clicked::Entry(entry))),
    });
    world.app.update();
}

fn creative_click(world: &mut LocalWorld, area: CreativeArea, count: u8) {
    let viewer = world.viewer;
    let click = CreativeClick {
        area,
        click: stacks::click(ClickKind::PickUp, 0, Clicked::Outside),
    };
    for _ in 0..count {
        world.app.world_mut().write_message(MenuInput {
            viewer,
            action: MenuAction::Creative(click.clone()),
        });
    }
    world.app.update();
}

fn send_server_cursor(world: &mut LocalWorld, stack: Option<Stack>) {
    let app_world = world.app.world();
    let value = stacks::value(app_world, stack);
    let names = RegistryNames::new(
        app_world.resource::<CurrentRegistries>(),
        app_world.resource::<ItemTable>(),
    );
    let contents = WireStack::write(value.as_ref().map(ItemStack::as_template), &names).unwrap();
    let mut body = Vec::new();
    ClientboundSetCursorItem { contents }
        .encode(&mut body)
        .unwrap();
    let viewer = world.viewer;
    world
        .app
        .world_mut()
        .trigger(Received::<ClientboundSetCursorItem>::new(
            viewer,
            body.into(),
        ));
}

fn set_up(world: &mut LocalWorld, row: &Row) {
    world.show_inventory(InventoryScreen::Open);
    creative_click(world, CreativeArea::Destroy, 1);
    if let Some(stack) = row.given_cursor {
        let shown = stacks::value(world.app.world(), stacks::held(stack.item, 1));
        creative_click(
            world,
            CreativeArea::Grid(shown, mcrs_minecraft_inventory_input::GridSlotAccess::Open),
            stack.count,
        );
    }
    let cleared: Vec<Entry> = (9..=45).map(stacks::empty).collect();
    world.give(&cleared);
    world.give(row.given);
    test_support::round_trip(&mut world.app).unwrap();
    world
        .app
        .world_mut()
        .resource_scope(|world, mut screen: Mut<CreativeScreenState>| {
            let content = world.resource::<CreativeTabContent>();
            screen.open(content);
            screen.select(CreativeTab::new(row.tab).expect("a creative tab"), content);
        });
    if row.server_cursor.is_some() {
        send_server_cursor(world, row.server_cursor);
    }
}

fn stack_of(world: &World, kind: Kind, count: u8) -> Stack {
    Stack {
        item: stacks::item_of(world, kind),
        count,
    }
}

fn sent_of(world: &World, action: &MenuAction) -> Option<Sent> {
    let (area, click) = match action {
        MenuAction::Creative(CreativeClick { area, click }) => (area, click),
        MenuAction::Close => return None,
        MenuAction::Click(_) | _ => {
            panic!("the creative screen sends only creative clicks, not {action:?}")
        }
    };
    let area = match area {
        CreativeArea::Grid(shown, _) => Area::Grid(
            shown
                .as_ref()
                .map(|shown| stack_of(world, shown.kind(), shown.count().get())),
        ),
        CreativeArea::Hotbar => Area::Hotbar,
        CreativeArea::Inventory => Area::Inventory,
        CreativeArea::Destroy => Area::Destroy,
    };
    Some(Sent {
        area,
        click: *click,
    })
}

fn assert_scroll_and_search(world: &World, row: &Row) {
    let screen = world.resource::<CreativeScreenState>();
    let content = world.resource::<CreativeTabContent>();
    match row.scroll {
        Scroll::Offset(offset) => assert!(
            (screen.scroll() - offset).abs() < 1e-9,
            "{}: the scroll offset {} is not {offset}",
            row.name,
            screen.scroll()
        ),
        Scroll::FirstShown(first) => {
            let shown = screen.grid_stack(0, content);
            let expected = screen.content(content).get(first);
            assert_eq!(
                shown, expected,
                "{}: the first grid slot shows {shown:?}, expected {expected:?}",
                row.name
            );
        }
    }
    assert_eq!(
        screen.search_text(),
        row.search,
        "{}: the search text",
        row.name
    );
    let Some(part) = row.shown_ids_contain else {
        return;
    };
    let shown = screen.content(content);
    let items = world.resource::<ItemTable>();
    let ids: Vec<String> = (0..shown.len())
        .filter_map(|index| shown.get(index))
        .map(|stack| {
            items
                .name(NameTable::Item, stack.kind().0)
                .unwrap()
                .to_string()
        })
        .collect();
    assert!(
        ids.iter().any(|id| id == "minecraft:diamond"),
        "{}: the content {ids:?} holds the diamond",
        row.name
    );
    assert!(
        ids.iter().all(|id| id.contains(part)),
        "{}: each stack of {ids:?} contains {part}",
        row.name
    );
}

fn assert_server_holds(world: &mut LocalWorld, row: &Row) {
    world.switch_game_mode(GameMode::Survival);
    world.clear_answers();
    for entry in row.entries {
        for _ in 0..2 {
            pick_up(world, entry.entry);
        }
    }
    world.assert_after_round_trip(row.name, Some(AGREED), &[], None);
    world.switch_game_mode(GameMode::Creative);
}

#[test]
fn each_gesture_on_the_creative_screen_gives_its_creative_click_and_the_same_stacks_on_both_sides()
{
    let mut world = LocalWorld::join(
        "creative-screen-clicks",
        local_world::discard_thrown_items,
        add_input,
    );
    world.switch_game_mode(GameMode::Creative);
    for row in ROWS {
        set_up(&mut world, row);
        world.clear_answers();
        world
            .app
            .world_mut()
            .resource_mut::<SentActions>()
            .0
            .clear();
        world
            .app
            .world_mut()
            .resource_mut::<JustPressed>()
            .0
            .clear();
        for frame in row.frames {
            play(&mut world.app, frame);
        }
        let held: Vec<Event> = (world.app.world().resource::<ButtonInput<KeyCode>>())
            .get_pressed()
            .map(|&key| Event::Lift(key))
            .collect();
        play(&mut world.app, &held);
        let app_world = world.app.world();
        let sent: Vec<Sent> = (app_world.resource::<SentActions>().0.iter())
            .filter_map(|action| sent_of(app_world, action))
            .collect();
        assert_eq!(sent, row.sent, "{}: the inputs", row.name);
        assert_eq!(
            app_world
                .resource::<CreativeScreenState>()
                .selected()
                .index(),
            row.selected,
            "{}: the selected tab",
            row.name
        );
        assert_eq!(world.menu_screen(), row.screen, "{}: the screen", row.name);
        assert_scroll_and_search(app_world, row);
        if let Some(keys) = row.just_pressed {
            assert_eq!(
                app_world.resource::<JustPressed>().0,
                keys,
                "{}: the keys that reach the key bindings",
                row.name
            );
        }
        world.assert_after_round_trip(row.name, Some(AGREED), row.entries, row.cursor);
        if row.cursor.is_none() {
            assert_server_holds(&mut world, row);
        }
    }
    world.leave();
}
