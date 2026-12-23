use crate::CreativeTabKind;
use mcrs_minecraft_gui_geometry::{GuiPoint, GuiRect};
use mcrs_minecraft_resource::{ResourceLocation, rl};

pub(crate) const PITCH: i32 = 27;
const SPRITE_WIDTH: i32 = 26;
const SPRITE_HEIGHT: i32 = 32;
const ICON_OFFSET: i32 = 5;

const TOP_SELECTED: [ResourceLocation<'static>; 7] = [
    rl!("minecraft:container/creative_inventory/tab_top_selected_1"),
    rl!("minecraft:container/creative_inventory/tab_top_selected_2"),
    rl!("minecraft:container/creative_inventory/tab_top_selected_3"),
    rl!("minecraft:container/creative_inventory/tab_top_selected_4"),
    rl!("minecraft:container/creative_inventory/tab_top_selected_5"),
    rl!("minecraft:container/creative_inventory/tab_top_selected_6"),
    rl!("minecraft:container/creative_inventory/tab_top_selected_7"),
];

const TOP_UNSELECTED: [ResourceLocation<'static>; 7] = [
    rl!("minecraft:container/creative_inventory/tab_top_unselected_1"),
    rl!("minecraft:container/creative_inventory/tab_top_unselected_2"),
    rl!("minecraft:container/creative_inventory/tab_top_unselected_3"),
    rl!("minecraft:container/creative_inventory/tab_top_unselected_4"),
    rl!("minecraft:container/creative_inventory/tab_top_unselected_5"),
    rl!("minecraft:container/creative_inventory/tab_top_unselected_6"),
    rl!("minecraft:container/creative_inventory/tab_top_unselected_7"),
];

const BOTTOM_SELECTED: [ResourceLocation<'static>; 7] = [
    rl!("minecraft:container/creative_inventory/tab_bottom_selected_1"),
    rl!("minecraft:container/creative_inventory/tab_bottom_selected_2"),
    rl!("minecraft:container/creative_inventory/tab_bottom_selected_3"),
    rl!("minecraft:container/creative_inventory/tab_bottom_selected_4"),
    rl!("minecraft:container/creative_inventory/tab_bottom_selected_5"),
    rl!("minecraft:container/creative_inventory/tab_bottom_selected_6"),
    rl!("minecraft:container/creative_inventory/tab_bottom_selected_7"),
];

const BOTTOM_UNSELECTED: [ResourceLocation<'static>; 7] = [
    rl!("minecraft:container/creative_inventory/tab_bottom_unselected_1"),
    rl!("minecraft:container/creative_inventory/tab_bottom_unselected_2"),
    rl!("minecraft:container/creative_inventory/tab_bottom_unselected_3"),
    rl!("minecraft:container/creative_inventory/tab_bottom_unselected_4"),
    rl!("minecraft:container/creative_inventory/tab_bottom_unselected_5"),
    rl!("minecraft:container/creative_inventory/tab_bottom_unselected_6"),
    rl!("minecraft:container/creative_inventory/tab_bottom_unselected_7"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CreativeTabEntry {
    pub(crate) id: ResourceLocation<'static>,
    pub(crate) kind: CreativeTabKind,
    pub(crate) row: CreativeTabRow,
    pub(crate) column: u8,
    pub(crate) alignment: CreativeTabAlignment,
    pub(crate) title_key: &'static str,
    pub(crate) icon: ResourceLocation<'static>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TabState {
    Selected,
    Unselected,
}

impl CreativeTabEntry {
    pub(crate) const fn is_right(&self) -> bool {
        matches!(self.alignment, CreativeTabAlignment::Right)
    }

    pub(crate) const fn selected_sprite(&self) -> ResourceLocation<'static> {
        tab_sprite(self.row, self.column, TabState::Selected)
    }

    pub(crate) const fn unselected_sprite(&self) -> ResourceLocation<'static> {
        tab_sprite(self.row, self.column, TabState::Unselected)
    }
}

pub(crate) const fn sprite_rect(row: CreativeTabRow, x: i32) -> GuiRect {
    let y = match row {
        CreativeTabRow::Top => -28,
        CreativeTabRow::Bottom => 132,
    };
    GuiRect::new(x, y, SPRITE_WIDTH, SPRITE_HEIGHT)
}

pub(crate) const fn icon_position(row: CreativeTabRow, x: i32) -> GuiPoint {
    let y = match row {
        CreativeTabRow::Top => -19,
        CreativeTabRow::Bottom => 139,
    };
    GuiPoint::new(x + ICON_OFFSET, y)
}

pub(crate) const fn tab_sprite(
    row: CreativeTabRow,
    column: u8,
    state: TabState,
) -> ResourceLocation<'static> {
    let sprites = match (row, state) {
        (CreativeTabRow::Top, TabState::Selected) => &TOP_SELECTED,
        (CreativeTabRow::Top, TabState::Unselected) => &TOP_UNSELECTED,
        (CreativeTabRow::Bottom, TabState::Selected) => &BOTTOM_SELECTED,
        (CreativeTabRow::Bottom, TabState::Unselected) => &BOTTOM_UNSELECTED,
    };
    column_sprite(column, sprites)
}

const fn column_sprite(
    column: u8,
    sprites: &[ResourceLocation<'static>; 7],
) -> ResourceLocation<'static> {
    let [first, second, third, fourth, fifth, sixth, seventh] = *sprites;
    match column {
        0 => first,
        1 => second,
        2 => third,
        3 => fourth,
        4 => fifth,
        5 => sixth,
        _ => seventh,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CreativeTabAlignment {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CreativeTabRow {
    Top,
    Bottom,
}
