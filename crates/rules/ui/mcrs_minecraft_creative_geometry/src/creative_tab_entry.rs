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

impl CreativeTabEntry {
    pub(crate) const fn sprite_rect(&self, x: i32) -> GuiRect {
        let y = match self.row {
            CreativeTabRow::Top => -28,
            CreativeTabRow::Bottom => 132,
        };
        GuiRect::new(x, y, SPRITE_WIDTH, SPRITE_HEIGHT)
    }

    pub(crate) const fn icon_position(&self, x: i32) -> GuiPoint {
        let y = match self.row {
            CreativeTabRow::Top => -19,
            CreativeTabRow::Bottom => 139,
        };
        GuiPoint::new(x + ICON_OFFSET, y)
    }

    pub(crate) const fn same_group(&self, other: &Self) -> bool {
        self.row as u8 == other.row as u8 && self.alignment as u8 == other.alignment as u8
    }

    pub(crate) const fn is_right(&self) -> bool {
        matches!(self.alignment, CreativeTabAlignment::Right)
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
