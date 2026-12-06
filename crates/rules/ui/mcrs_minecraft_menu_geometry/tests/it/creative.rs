use mcrs_minecraft_client_widget::GuiPoint;
use mcrs_minecraft_keys::creative_mode_tab;
use mcrs_minecraft_menu_geometry::CREATIVE_TABS;
use mcrs_minecraft_menu_geometry::CreativeGeometry;
use mcrs_minecraft_menu_geometry::CreativeHit;
use mcrs_minecraft_menu_geometry::CreativeScroll;
use mcrs_minecraft_menu_geometry::CreativeTabIndex;
use mcrs_minecraft_menu_geometry::CreativeTabKind;
use mcrs_minecraft_menu_geometry::VisibleTabs;

const BUILDING_BLOCKS: CreativeTabIndex = tab(0);
const COLORED_BLOCKS: CreativeTabIndex = tab(1);
const SEARCH: CreativeTabIndex = tab(6);
const INVENTORY: CreativeTabIndex = tab(13);

#[expect(
    clippy::panic,
    reason = "a constant evaluation fails the build for an index out of the tab table"
)]
const fn tab(index: usize) -> CreativeTabIndex {
    match CreativeTabIndex::new(index) {
        Some(tab) => tab,
        None => panic!("the creative tabs hold the index"),
    }
}

#[test]
fn the_tabs_follow_the_registry_order() {
    let ids: Vec<_> = CREATIVE_TABS.iter().map(|tab| tab.id).collect();
    assert_eq!(ids, creative_mode_tab::ENTRIES);
}

#[test]
fn the_tab_columns_give_the_x_positions() {
    let positions = [0, 27, 54, 81, 108, 142, 169];
    for tab in &CREATIVE_TABS {
        assert_eq!(tab.x(), positions[usize::from(tab.column)], "{}", tab.id);
    }
}

#[test]
fn the_tab_row_and_column_name_the_sprites() {
    let cases = [
        (
            BUILDING_BLOCKS,
            "tab_top_selected_1",
            "tab_top_unselected_1",
        ),
        (SEARCH, "tab_top_selected_7", "tab_top_unselected_7"),
        (
            INVENTORY,
            "tab_bottom_selected_7",
            "tab_bottom_unselected_7",
        ),
    ];
    for (index, selected, unselected) in cases {
        let tab = index.tab();
        assert_eq!(
            tab.selected_sprite().path(),
            format!("container/creative_inventory/{selected}"),
        );
        assert_eq!(
            tab.unselected_sprite().path(),
            format!("container/creative_inventory/{unselected}"),
        );
    }
}

#[test]
fn the_slots_have_their_item_positions() {
    let cases = [
        (CreativeHit::GridSlot(0), Some((9, 18))),
        (CreativeHit::GridSlot(8), Some((153, 18))),
        (CreativeHit::GridSlot(44), Some((153, 90))),
        (CreativeHit::GridSlot(45), None),
        (CreativeHit::HotbarSlot(8), Some((153, 112))),
        (CreativeHit::HotbarSlot(9), None),
        (CreativeHit::InventoryEntry(4), None),
        (CreativeHit::InventoryEntry(5), Some((54, 6))),
        (CreativeHit::InventoryEntry(8), Some((108, 33))),
        (CreativeHit::InventoryEntry(9), Some((9, 54))),
        (CreativeHit::InventoryEntry(35), Some((153, 90))),
        (CreativeHit::InventoryEntry(36), Some((9, 112))),
        (CreativeHit::InventoryEntry(44), Some((153, 112))),
        (CreativeHit::InventoryEntry(45), Some((35, 20))),
        (CreativeHit::InventoryEntry(46), None),
        (CreativeHit::DestroySlot, Some((173, 112))),
        (CreativeHit::ScrollBar, None),
    ];
    for (hit, expected) in cases {
        assert_eq!(
            hit.corner(),
            expected.map(|(x, y)| GuiPoint::new(x, y)),
            "{hit:?}"
        );
    }
}

#[test]
fn the_tab_kind_places_its_slots_in_draw_order() {
    let grid_then_hotbar: Vec<_> = (0..45)
        .map(CreativeHit::GridSlot)
        .chain((0..9).map(CreativeHit::HotbarSlot))
        .collect();
    let inventory: Vec<_> = (5..=45).map(CreativeHit::InventoryEntry).collect();
    let cases = [
        (CreativeTabKind::Items, &grid_then_hotbar),
        (CreativeTabKind::SavedHotbars, &grid_then_hotbar),
        (CreativeTabKind::Search, &grid_then_hotbar),
        (CreativeTabKind::SurvivalInventory, &inventory),
    ];
    for (kind, expected) in cases {
        let slots: Vec<_> = CreativeGeometry::slots(kind).collect();
        assert_eq!(&slots, expected, "{kind:?}");
    }
}

#[test]
fn the_pointer_hits_one_part_of_the_screen() {
    use CreativeHit::*;
    use CreativeTabKind::*;
    let all = CreativeTabIndex::all().fold(VisibleTabs::always(), VisibleTabs::with);
    let without_colored = CreativeTabIndex::all()
        .filter(|&tab| tab != COLORED_BLOCKS)
        .fold(VisibleTabs::NONE, VisibleTabs::with);
    let window = CreativeGeometry::window(427, 240);
    assert_eq!(window, GuiPoint::new(116, 52));
    let cases = [
        (0, 0, Items, all, Tab(BUILDING_BLOCKS)),
        (0, 0, Items, VisibleTabs::always(), Empty),
        (26, -32, Items, all, Tab(BUILDING_BLOCKS)),
        (27, -32, Items, all, Tab(COLORED_BLOCKS)),
        (27, -32, Items, without_colored, Outside),
        (0, -33, Items, all, Outside),
        (195, 0, Items, all, Tab(SEARCH)),
        (196, 0, Items, all, Outside),
        (169, 136, Items, all, Tab(INVENTORY)),
        (195, 168, Items, all, Tab(INVENTORY)),
        (169, 169, Items, all, Outside),
        (-1, 60, Items, all, Outside),
        (195, 60, Items, all, Outside),
        (9, 18, Items, all, GridSlot(0)),
        (24, 33, Items, all, GridSlot(0)),
        (25, 18, Items, all, Empty),
        (168, 105, Items, all, GridSlot(44)),
        (9, 112, SavedHotbars, all, HotbarSlot(0)),
        (168, 127, Items, all, HotbarSlot(8)),
        (175, 18, Items, all, ScrollBar),
        (188, 129, Items, all, ScrollBar),
        (189, 18, Items, all, Empty),
        (82, 6, Search, all, SearchBox),
        (161, 14, Search, all, SearchBox),
        (82, 6, Items, all, Empty),
        (54, 6, SurvivalInventory, all, InventoryEntry(5)),
        (9, 54, SurvivalInventory, all, InventoryEntry(9)),
        (9, 112, SurvivalInventory, all, InventoryEntry(36)),
        (35, 20, SurvivalInventory, all, InventoryEntry(45)),
        (188, 127, SurvivalInventory, all, DestroySlot),
        (9, 18, SurvivalInventory, all, Empty),
        (175, 18, SurvivalInventory, all, Empty),
    ];
    for (x, y, selected, visible, hit) in cases {
        let pointer = GuiPoint::new(window.x + x, window.y + y);
        assert_eq!(
            CreativeGeometry::hit(window, pointer, selected, visible),
            hit,
            "(left + {x}, top + {y}) in {selected:?}"
        );
    }
}

#[test]
fn the_hover_rectangle_gives_the_tab_title() {
    let all = CreativeTabIndex::all().fold(VisibleTabs::always(), VisibleTabs::with);
    let window = GuiPoint::new(10, 40);
    let cases = [
        (2, -30, all, Some(BUILDING_BLOCKS)),
        (24, -2, all, Some(BUILDING_BLOCKS)),
        (1, -30, all, None),
        (25, -30, all, None),
        (2, -31, all, None),
        (2, -1, all, None),
        (2, -30, VisibleTabs::always(), None),
        (171, 138, all, Some(INVENTORY)),
        (171, 167, all, None),
    ];
    for (x, y, visible, tab) in cases {
        let pointer = GuiPoint::new(window.x + x, window.y + y);
        assert_eq!(
            CreativeGeometry::tab_under(window, pointer, visible),
            tab,
            "(left + {x}, top + {y})"
        );
    }
}

#[test]
fn the_scroll_offset_selects_the_first_row_and_the_thumb() {
    use CreativeTabKind::*;
    let dragged = |len: usize, mouse_y: f64| {
        let mut scroll = CreativeScroll::top(Items, len);
        scroll.drag(52, mouse_y);
        scroll
    };
    let at_bottom = dragged(46, 52.0 + 122.5);
    assert_eq!(at_bottom.content_index(0), Some(9));
    assert_eq!(dragged(72, 52.0 + 74.0).content_index(0), Some(18));
    assert_eq!(
        dragged(72, 52.0 + 25.5 + 0.49 * 97.0).content_index(0),
        Some(9)
    );
    let mut emptied = at_bottom;
    emptied.change_content(0);
    assert_eq!(emptied.content_index(0), Some(0));
    assert_eq!(at_bottom.thumb().map(|thumb| thumb.rect.y), Some(113));
    assert_eq!(dragged(46, 52.0 + 25.5).fraction(), 0.0);
    assert_eq!(at_bottom.fraction(), 1.0);
    assert_eq!(dragged(46, 52.0 + 74.0).fraction(), 0.5);
    assert_eq!(dragged(45, 52.0 + 74.0).fraction(), 0.0);
    let mut fits = CreativeScroll::top(Items, 45);
    fits.wheel(-1.0);
    assert_eq!(fits.content_index(0), Some(0));
    assert_eq!(
        CreativeScroll::top(Items, 46)
            .thumb()
            .map(|thumb| thumb.sprite),
        Some(CreativeGeometry::SCROLLER)
    );
    assert_eq!(
        CreativeScroll::top(Search, 45)
            .thumb()
            .map(|thumb| thumb.sprite),
        Some(CreativeGeometry::SCROLLER_DISABLED)
    );
    assert_eq!(CreativeScroll::top(SurvivalInventory, 100).thumb(), None);
}
