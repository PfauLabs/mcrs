use mcrs_minecraft_container_click::{Click, Clicked, StackPresence};
use mcrs_minecraft_container_gesture::GestureHit;
use mcrs_minecraft_inventory_input::{CreativeArea, CreativeClick, MenuAction};
use mcrs_minecraft_menu_geometry::{CreativeHit, CreativeTab};

use mcrs_minecraft_item_stack::ItemStack;

pub trait GridStacks {
    fn stack(&self, slot: u16) -> Option<&ItemStack>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoGrid;

impl GridStacks for NoGrid {
    fn stack(&self, _slot: u16) -> Option<&ItemStack> {
        None
    }
}

const DESTROY_SLOT_ENTRY: u16 = 46;

#[derive(Clone, Copy, Debug)]
pub enum Hover {
    RecipeBookButton,
    Menu(Clicked),
    Creative(CreativeHit),
}

pub struct CreativeTarget {
    pub clicked: Clicked,
    pub area: CreativeArea,
}

impl Hover {
    pub fn hit(self, grid: Option<&impl GridStacks>) -> GestureHit {
        match self {
            Self::RecipeBookButton => GestureHit {
                clicked: Some(Clicked::Nowhere),
                entry: None,
                target: None,
                takes_left_press: true,
                permits_drag: true,
            },
            Self::Menu(clicked) => GestureHit {
                clicked: Some(clicked),
                entry: match clicked {
                    Clicked::Entry(index) => Some(index),
                    Clicked::Outside | Clicked::Nowhere => None,
                },
                target: None,
                takes_left_press: false,
                permits_drag: true,
            },
            Self::Creative(hit) => creative_hit(hit, grid),
        }
    }

    #[must_use]
    pub fn tab(self) -> Option<CreativeTab> {
        match self {
            Self::Creative(CreativeHit::Tab(tab)) => Some(tab),
            Self::RecipeBookButton | Self::Menu(_) | Self::Creative(_) => None,
        }
    }
}

fn creative_hit(hit: CreativeHit, grid: Option<&impl GridStacks>) -> GestureHit {
    GestureHit {
        clicked: creative_target(hit, grid).map(|target| target.clicked),
        entry: hit.menu_index(),
        target: grid_target(hit, grid),
        takes_left_press: matches!(hit, CreativeHit::Tab(_) | CreativeHit::ScrollBar),
        permits_drag: !matches!(hit, CreativeHit::GridSlot(_) | CreativeHit::DestroySlot),
    }
}

pub fn creative_target(hit: CreativeHit, grid: Option<&impl GridStacks>) -> Option<CreativeTarget> {
    match hit {
        CreativeHit::GridSlot(slot) => Some(CreativeTarget {
            clicked: Clicked::Entry(slot),
            area: CreativeArea::Grid(grid.and_then(|grid| grid.stack(slot)).cloned()),
        }),
        CreativeHit::DestroySlot => Some(CreativeTarget {
            clicked: Clicked::Entry(DESTROY_SLOT_ENTRY),
            area: CreativeArea::Destroy,
        }),
        CreativeHit::Outside => Some(CreativeTarget {
            clicked: Clicked::Outside,
            area: CreativeArea::Inventory,
        }),
        CreativeHit::HotbarSlot(_) => Some(CreativeTarget {
            clicked: hit.menu_index().map_or(Clicked::Nowhere, Clicked::Entry),
            area: CreativeArea::Hotbar,
        }),
        CreativeHit::InventoryEntry(_) => Some(CreativeTarget {
            clicked: hit.menu_index().map_or(Clicked::Nowhere, Clicked::Entry),
            area: CreativeArea::Inventory,
        }),
        CreativeHit::Tab(_)
        | CreativeHit::ScrollBar
        | CreativeHit::SearchBox
        | CreativeHit::Empty => None,
    }
}

#[must_use]
pub fn inventory_click(click: Click) -> MenuAction {
    MenuAction::Creative(CreativeClick {
        area: CreativeArea::Inventory,
        click,
    })
}

fn grid_target(hit: CreativeHit, grid: Option<&impl GridStacks>) -> Option<StackPresence> {
    match hit {
        CreativeHit::GridSlot(slot) => Some(match grid.and_then(|grid| grid.stack(slot)) {
            Some(_) => StackPresence::Stack,
            None => StackPresence::Empty,
        }),
        CreativeHit::DestroySlot => Some(StackPresence::Empty),
        CreativeHit::HotbarSlot(_)
        | CreativeHit::InventoryEntry(_)
        | CreativeHit::Tab(_)
        | CreativeHit::ScrollBar
        | CreativeHit::SearchBox
        | CreativeHit::Empty
        | CreativeHit::Outside => None,
    }
}
