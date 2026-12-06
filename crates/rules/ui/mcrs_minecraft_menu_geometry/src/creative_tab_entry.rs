use mcrs_minecraft_client_widget::GuiPoint;
use mcrs_minecraft_client_widget::GuiRect;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::rl;

use crate::CreativeTabKind;
use crate::creative_tab_alignment::CreativeTabAlignment;
use crate::creative_tab_kind::WINDOW_HEIGHT;
use crate::creative_tab_kind::WINDOW_WIDTH;
use crate::creative_tab_row::CreativeTabRow;

const PITCH: i32 = 27;
const COLUMNS: i32 = 7;
const SPRITE_WIDTH: i32 = 26;
const SPRITE_HEIGHT: i32 = 32;
const ICON_OFFSET: i32 = 5;
const CLICK_WIDTH: i32 = 27;
const CLICK_HEIGHT: i32 = 33;
const HOVER_INSET: i32 = 2;
const HOVER_WIDTH: i32 = 23;
const HOVER_HEIGHT: i32 = 29;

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

impl CreativeTabEntry {
    pub(crate) const fn x(&self) -> i32 {
        let column = self.column as i32;
        match self.alignment {
            CreativeTabAlignment::Left => PITCH * column,
            CreativeTabAlignment::Right => WINDOW_WIDTH - PITCH * (COLUMNS - column) + 1,
        }
    }

    pub(crate) const fn sprite_rect(&self) -> GuiRect {
        let y = match self.row {
            CreativeTabRow::Top => -28,
            CreativeTabRow::Bottom => 132,
        };
        GuiRect::new(self.x(), y, SPRITE_WIDTH, SPRITE_HEIGHT)
    }

    pub(crate) const fn icon_position(&self) -> GuiPoint {
        let y = match self.row {
            CreativeTabRow::Top => -19,
            CreativeTabRow::Bottom => 139,
        };
        GuiPoint::new(self.x() + ICON_OFFSET, y)
    }

    pub(crate) const fn click_rect(&self) -> GuiRect {
        let y = match self.row {
            CreativeTabRow::Top => -32,
            CreativeTabRow::Bottom => WINDOW_HEIGHT,
        };
        GuiRect::new(self.x(), y, CLICK_WIDTH, CLICK_HEIGHT)
    }

    pub(crate) const fn hover_rect(&self) -> GuiRect {
        let y = match self.row {
            CreativeTabRow::Top => -30,
            CreativeTabRow::Bottom => 138,
        };
        GuiRect::new(self.x() + HOVER_INSET, y, HOVER_WIDTH, HOVER_HEIGHT)
    }

    pub(crate) const fn selected_sprite(&self) -> ResourceLocation<'static> {
        match self.row {
            CreativeTabRow::Top => self.column_sprite(&TOP_SELECTED),
            CreativeTabRow::Bottom => self.column_sprite(&BOTTOM_SELECTED),
        }
    }

    pub(crate) const fn unselected_sprite(&self) -> ResourceLocation<'static> {
        match self.row {
            CreativeTabRow::Top => self.column_sprite(&TOP_UNSELECTED),
            CreativeTabRow::Bottom => self.column_sprite(&BOTTOM_UNSELECTED),
        }
    }

    const fn column_sprite(
        &self,
        sprites: &[ResourceLocation<'static>; 7],
    ) -> ResourceLocation<'static> {
        let [first, second, third, fourth, fifth, sixth, seventh] = *sprites;
        match self.column {
            0 => first,
            1 => second,
            2 => third,
            3 => fourth,
            4 => fifth,
            5 => sixth,
            _ => seventh,
        }
    }
}
