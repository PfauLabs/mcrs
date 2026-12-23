use mcrs_minecraft_gui_geometry::GuiPoint;

use crate::CreativeTab;
use mcrs_minecraft_menu_geometry::Grid;

pub(crate) const GRID_COLUMNS: u16 = 9;
pub(crate) const GRID_ROWS: u16 = 5;
pub(crate) const GRID_SLOTS: u16 = GRID_COLUMNS * GRID_ROWS;
pub(crate) const HEAD_MENU_INDEX: u16 = 5;
const CHEST_MENU_INDEX: u16 = 6;
const LEGS_MENU_INDEX: u16 = 7;
const FEET_MENU_INDEX: u16 = 8;
const MAIN_MENU_START: u16 = 9;
const HOTBAR_MENU_START: u16 = 36;
const OFF_HAND_MENU_INDEX: u16 = 45;
pub(crate) const INVENTORY_END: u16 = OFF_HAND_MENU_INDEX + 1;
const DESTROY_SLOT: GuiPoint = GuiPoint::new(173, 112);

const GRID: Grid = Grid {
    origin: GuiPoint::new(9, 18),
    columns: GRID_COLUMNS,
    rows: GRID_ROWS,
};
const HOTBAR: Grid = Grid {
    origin: GuiPoint::new(9, 112),
    columns: GRID_COLUMNS,
    rows: 1,
};
const MAIN_INVENTORY: Grid = Grid {
    origin: GuiPoint::new(9, 54),
    columns: GRID_COLUMNS,
    rows: 3,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CreativeHit {
    Tab(CreativeTab),
    GridSlot(u16),
    HotbarSlot(u16),
    InventoryEntry(u16),
    DestroySlot,
    ScrollBar,
    SearchBox,
    PrevPage,
    NextPage,
    Empty,
    Outside,
}

impl CreativeHit {
    #[must_use]
    pub const fn menu_index(self) -> Option<u16> {
        match self {
            Self::HotbarSlot(column) => column.checked_add(HOTBAR_MENU_START),
            Self::InventoryEntry(index) => Some(index),
            Self::Tab(_)
            | Self::GridSlot(_)
            | Self::DestroySlot
            | Self::ScrollBar
            | Self::SearchBox
            | Self::PrevPage
            | Self::NextPage
            | Self::Empty
            | Self::Outside => None,
        }
    }

    #[must_use]
    pub fn corner(self) -> Option<GuiPoint> {
        match self {
            Self::GridSlot(slot) => GRID.corner(slot),
            Self::HotbarSlot(column) => HOTBAR.corner(column),
            Self::InventoryEntry(index) => inventory_entry(index),
            Self::DestroySlot => Some(DESTROY_SLOT),
            Self::Tab(_)
            | Self::ScrollBar
            | Self::SearchBox
            | Self::PrevPage
            | Self::NextPage
            | Self::Empty
            | Self::Outside => None,
        }
    }
}

fn inventory_entry(menu_index: u16) -> Option<GuiPoint> {
    match menu_index {
        HEAD_MENU_INDEX => Some(GuiPoint::new(54, 6)),
        CHEST_MENU_INDEX => Some(GuiPoint::new(54, 33)),
        LEGS_MENU_INDEX => Some(GuiPoint::new(108, 6)),
        FEET_MENU_INDEX => Some(GuiPoint::new(108, 33)),
        OFF_HAND_MENU_INDEX => Some(GuiPoint::new(35, 20)),
        HOTBAR_MENU_START.. => HOTBAR.corner(menu_index - HOTBAR_MENU_START),
        MAIN_MENU_START.. => MAIN_INVENTORY.corner(menu_index - MAIN_MENU_START),
        _ => None,
    }
}
