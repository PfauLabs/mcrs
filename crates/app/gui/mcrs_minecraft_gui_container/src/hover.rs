use mcrs_minecraft_container_click::{Clicked, StackPresence};
use mcrs_minecraft_container_gesture::{GestureHit, TargetEntry};
use mcrs_minecraft_inventory_input::{CreativeArea, GridSlotAccess};

use mcrs_minecraft_item_stack::ItemStack;

pub trait GridStacks {
    fn stack(&self, slot: u16) -> Option<&ItemStack>;

    fn access(&self, _slot: u16) -> GridSlotAccess {
        GridSlotAccess::Open
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoGrid;

impl GridStacks for NoGrid {
    fn stack(&self, _slot: u16) -> Option<&ItemStack> {
        None
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ScreenArea {
    Grid(u16),
    Destroy,
    Hotbar,
    Inventory,
}

#[derive(Clone, Copy, Debug)]
pub struct ScreenTarget {
    pub clicked: Clicked,
    pub area: ScreenArea,
}

impl ScreenTarget {
    #[must_use]
    pub fn creative_area(self, grid: Option<&impl GridStacks>) -> CreativeArea {
        match self.area {
            ScreenArea::Grid(slot) => match grid {
                Some(grid) => CreativeArea::Grid(grid.stack(slot).cloned(), grid.access(slot)),
                None => CreativeArea::Grid(None, GridSlotAccess::Open),
            },
            ScreenArea::Destroy => CreativeArea::Destroy,
            ScreenArea::Hotbar => CreativeArea::Hotbar,
            ScreenArea::Inventory => CreativeArea::Inventory,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ScreenHover<H> {
    pub part: H,
    pub target: Option<ScreenTarget>,
    pub entry: Option<TargetEntry>,
    pub takes_left_press: bool,
    pub permits_drag: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Hover<H = ()> {
    RecipeBookButton,
    Menu(Clicked),
    Screen(ScreenHover<H>),
}

impl<H: Copy> Hover<H> {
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
                    Clicked::Entry(index) => Some(TargetEntry::Menu(index)),
                    Clicked::Outside | Clicked::Nowhere => None,
                },
                target: None,
                takes_left_press: false,
                permits_drag: true,
            },
            Self::Screen(screen) => GestureHit {
                clicked: screen.target.map(|target| target.clicked),
                entry: screen.entry,
                target: screen
                    .target
                    .and_then(|target| stack_presence(target.area, grid)),
                takes_left_press: screen.takes_left_press,
                permits_drag: screen.permits_drag,
            },
        }
    }
}

fn stack_presence(area: ScreenArea, grid: Option<&impl GridStacks>) -> Option<StackPresence> {
    match area {
        ScreenArea::Grid(slot) => Some(match grid.and_then(|grid| grid.stack(slot)) {
            Some(_) => StackPresence::Stack,
            None => StackPresence::Empty,
        }),
        ScreenArea::Destroy => Some(StackPresence::Empty),
        ScreenArea::Hotbar | ScreenArea::Inventory => None,
    }
}
