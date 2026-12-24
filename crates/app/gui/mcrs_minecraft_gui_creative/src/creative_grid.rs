use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_container_gesture::TargetEntry;
use mcrs_minecraft_creative_geometry::{CreativeGeometry, CreativeHit, CreativeTabKind};
use mcrs_minecraft_gui_container::hover::{Hover, ScreenArea, ScreenHover, ScreenTarget};
use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_inventory_input::{CreativeArea, GridSlotAccess};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::Registries;

use crate::creative_screen_state::CreativeScreenState;
use crate::creative_tab_content::CreativeTabContent;
use crate::loaded_creative_report::LoadedCreativeReport;
use crate::saved_hotbars::grid_slot_access;
use mcrs_minecraft_gui_container::hover::GridStacks;

const DESTROY_SLOT_ENTRY: u16 = 46;

#[derive(Clone, Copy)]
pub(crate) struct GridAccess<'a> {
    pub(crate) registries: &'a Registries,
    pub(crate) items: &'a ItemTable,
    pub(crate) report: Option<&'a LoadedCreativeReport>,
}

#[derive(Clone, Copy)]
pub(crate) struct CreativeGrid<'a> {
    pub(crate) state: &'a CreativeScreenState,
    pub(crate) content: &'a CreativeTabContent,
    pub(crate) access: Option<GridAccess<'a>>,
}

impl GridStacks for CreativeGrid<'_> {
    fn stack(&self, slot: u16) -> Option<&ItemStack> {
        CreativeGrid::stack(*self, slot)
    }

    fn access(&self, slot: u16) -> GridSlotAccess {
        if self.state.selected().kind() != CreativeTabKind::SavedHotbars {
            return GridSlotAccess::Open;
        }
        let (Some(stack), Some(access)) = (CreativeGrid::stack(*self, slot), self.access) else {
            return GridSlotAccess::Open;
        };
        grid_slot_access(stack, access.registries, access.items, access.report)
    }
}

impl<'a> CreativeGrid<'a> {
    pub(crate) fn stack(self, slot: u16) -> Option<&'a ItemStack> {
        self.state.grid_stack(slot, self.content)
    }

    pub(crate) fn menu_area(self) -> CreativeArea {
        match self.state.selected().kind() {
            CreativeTabKind::SurvivalInventory => CreativeArea::Inventory,
            CreativeTabKind::Items | CreativeTabKind::SavedHotbars | CreativeTabKind::Search => {
                CreativeArea::Hotbar
            }
        }
    }

    pub(crate) fn hit(self, width: i32, height: i32, pointer: GuiPoint) -> CreativeHit {
        CreativeGeometry::new(
            width,
            height,
            self.state.selected(),
            self.content.visible_tabs(),
        )
        .hit(pointer)
    }

    pub(crate) fn searches(self) -> bool {
        self.state.selected().kind() == CreativeTabKind::Search
    }

    pub(crate) fn can_scroll(self) -> bool {
        self.state.can_scroll()
    }
}

pub(crate) fn creative_hover(hit: CreativeHit) -> Hover<CreativeHit> {
    let target = match hit {
        CreativeHit::GridSlot(slot) => Some(ScreenTarget {
            clicked: Clicked::Entry(slot),
            area: ScreenArea::Grid(slot),
        }),
        CreativeHit::DestroySlot => Some(ScreenTarget {
            clicked: Clicked::Entry(DESTROY_SLOT_ENTRY),
            area: ScreenArea::Destroy,
        }),
        CreativeHit::Outside => Some(ScreenTarget {
            clicked: Clicked::Outside,
            area: ScreenArea::Inventory,
        }),
        CreativeHit::HotbarSlot(_) => Some(ScreenTarget {
            clicked: hit.menu_index().map_or(Clicked::Nowhere, Clicked::Entry),
            area: ScreenArea::Hotbar,
        }),
        CreativeHit::InventoryEntry(_) => Some(ScreenTarget {
            clicked: hit.menu_index().map_or(Clicked::Nowhere, Clicked::Entry),
            area: ScreenArea::Inventory,
        }),
        CreativeHit::Tab(_)
        | CreativeHit::ScrollBar
        | CreativeHit::SearchBox
        | CreativeHit::Empty => None,
    };
    Hover::Screen(ScreenHover {
        part: hit,
        target,
        entry: match hit {
            CreativeHit::GridSlot(slot) => Some(TargetEntry::Grid(slot)),
            CreativeHit::DestroySlot => Some(TargetEntry::Destroy),
            _ => hit.menu_index().map(TargetEntry::Menu),
        },
        takes_left_press: matches!(hit, CreativeHit::Tab(_) | CreativeHit::ScrollBar),
        permits_drag: !matches!(hit, CreativeHit::GridSlot(_) | CreativeHit::DestroySlot),
    })
}

pub(crate) fn creative_part(hover: Hover<CreativeHit>) -> Option<CreativeHit> {
    match hover {
        Hover::Screen(screen) => Some(screen.part),
        Hover::RecipeBookButton | Hover::Menu(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use core::array;

    use mcrs_minecraft_creative_geometry::CreativeTab;
    use mcrs_minecraft_creative_report::CreativeReport;
    use mcrs_minecraft_gui_fixtures::gui_test_assets::TABLE;
    use mcrs_minecraft_item_shape::{NameLookup, NameTable};
    use mcrs_minecraft_item_stack::{Count, Kind};
    use mcrs_minecraft_registry_fixtures::test_registries;
    use mcrs_minecraft_resource::ResourceLocation;

    use super::*;
    use crate::saved_hotbars::SAVED_HOTBAR_SLOTS;

    fn stack(item: &str, count: u8) -> ItemStack {
        let id = TABLE
            .id(NameTable::Item, ResourceLocation::read(item).unwrap())
            .unwrap();
        ItemStack::new(Kind(id), Count::new(count).unwrap())
    }

    #[test]
    fn saved_hotbars_grid_reports_disabled_feature_slots() {
        let tabs: Vec<String> = CreativeTab::all()
            .filter(|tab| tab.kind() == CreativeTabKind::Items)
            .map(|tab| {
                format!(
                    r#""{}": {{ "needs_operator": false, "tab_list": [], "search_list": [] }}"#,
                    tab.id()
                )
            })
            .collect();
        let report_json = format!(
            r#"{{ "item_features": {{ "minecraft:cyan_wool": ["minecraft:vanilla", "minecraft:trade_rebalance"] }}, "tabs": {{ {} }} }}"#,
            tabs.join(", ")
        );
        let report =
            LoadedCreativeReport(Some(CreativeReport::read(report_json.as_bytes()).unwrap()));

        let mut content = CreativeTabContent::default();
        let mut slots: Box<[Option<ItemStack>; SAVED_HOTBAR_SLOTS]> =
            Box::new(array::from_fn(|_| None));
        slots[0] = Some(stack("minecraft:cyan_wool", 4));
        slots[1] = Some(stack("minecraft:stone", 9));
        content.set_saved_hotbars(1, slots);

        let mut state = CreativeScreenState::default();
        state.select(CreativeTab::new(5).unwrap(), &content);

        let grid = CreativeGrid {
            state: &state,
            content: &content,
            access: Some(GridAccess {
                registries: test_registries(),
                items: &TABLE,
                report: Some(&report),
            }),
        };
        assert_eq!(GridStacks::access(&grid, 0), GridSlotAccess::Disabled);
        assert_eq!(GridStacks::access(&grid, 1), GridSlotAccess::Open);
        assert_eq!(GridStacks::access(&grid, 2), GridSlotAccess::Open);
    }
}
