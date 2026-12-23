use mcrs_minecraft_creative_geometry::CreativeGeometry;
use mcrs_minecraft_creative_geometry::CreativeHit;
use mcrs_minecraft_creative_geometry::CreativeScroll;
use mcrs_minecraft_creative_geometry::CreativeTab;
use mcrs_minecraft_creative_geometry::CreativeTabKind;
use mcrs_minecraft_creative_geometry::VisibleTabs;
use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_keys::creative_mode_tab;
use mcrs_minecraft_resource::rl;

const BUILDING_BLOCKS: CreativeTab = tab(0);
const COLORED_BLOCKS: CreativeTab = tab(1);
const NATURAL_BLOCKS: CreativeTab = tab(2);
const SAVED_HOTBARS: CreativeTab = tab(5);
const SEARCH: CreativeTab = tab(6);
const INVENTORY: CreativeTab = tab(13);

#[expect(
    clippy::panic,
    reason = "a constant evaluation fails the build for an index out of the tab table"
)]
const fn tab(index: usize) -> CreativeTab {
    match CreativeTab::new(index) {
        Some(tab) => tab,
        None => panic!("the creative tabs hold the index"),
    }
}

fn tab_of(kind: CreativeTabKind) -> CreativeTab {
    match kind {
        CreativeTabKind::Items => BUILDING_BLOCKS,
        CreativeTabKind::SavedHotbars => SAVED_HOTBARS,
        CreativeTabKind::Search => SEARCH,
        CreativeTabKind::SurvivalInventory => INVENTORY,
    }
}

fn all_tabs() -> VisibleTabs {
    CreativeTab::all().fold(VisibleTabs::always(), VisibleTabs::with)
}

#[test]
fn the_tabs_follow_the_registry_order() {
    let ids: Vec<_> = CreativeTab::all().filter_map(CreativeTab::id).collect();
    assert_eq!(ids, creative_mode_tab::ENTRIES);
}

#[test]
fn the_tab_columns_give_the_x_positions() {
    let positions = [0, 27, 54, 81, 108, 142, 169];
    let all = all_tabs();
    let geometry = CreativeGeometry::new(427, 240, BUILDING_BLOCKS, 0, &all);
    let pictures: Vec<_> = geometry.tabs().collect();
    assert_eq!(pictures.len(), CreativeTab::COUNT);
    for picture in pictures {
        let column = picture.tab.index() % positions.len();
        assert_eq!(picture.area.x, positions[column], "{:?}", picture.tab.id());
    }
}

#[test]
fn the_tab_row_and_column_name_the_sprites() {
    let all = all_tabs();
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
    for (tab, selected, unselected) in cases {
        let sprite_when = |chosen: CreativeTab| {
            let geometry = CreativeGeometry::new(427, 240, chosen, 0, &all);
            let picture = geometry.tabs().find(|picture| picture.tab == tab).unwrap();
            picture.sprite.path()
        };
        assert_eq!(
            sprite_when(tab),
            format!("container/creative_inventory/{selected}"),
        );
        assert_eq!(
            sprite_when(COLORED_BLOCKS),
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
        let always = VisibleTabs::always();
        let geometry = CreativeGeometry::new(427, 240, tab_of(kind), 0, &always);
        let slots: Vec<_> = geometry.slots().collect();
        assert_eq!(&slots, expected, "{kind:?}");
    }
}

#[test]
fn the_pointer_hits_one_part_of_the_screen() {
    use CreativeHit::*;
    use CreativeTabKind::*;
    let all = CreativeTab::all().fold(VisibleTabs::always(), VisibleTabs::with);
    let always = VisibleTabs::always();
    let without_colored = CreativeTab::all()
        .filter(|&tab| tab != COLORED_BLOCKS)
        .fold(VisibleTabs::NONE, VisibleTabs::with);
    let window = CreativeGeometry::new(427, 240, BUILDING_BLOCKS, 0, &all).window();
    assert_eq!(window, GuiPoint::new(116, 52));
    let cases = [
        (0, 0, Items, &all, Tab(BUILDING_BLOCKS)),
        (0, 0, Items, &always, Empty),
        (25, -28, Items, &all, Tab(BUILDING_BLOCKS)),
        (27, -28, Items, &all, Tab(COLORED_BLOCKS)),
        (27, -28, Items, &without_colored, Tab(NATURAL_BLOCKS)),
        (0, -29, Items, &all, Outside),
        (0, -50, Items, &all, Outside),
        (194, 0, Items, &all, Tab(SEARCH)),
        (196, 0, Items, &all, Outside),
        (169, 136, Items, &all, Tab(INVENTORY)),
        (194, 163, Items, &all, Tab(INVENTORY)),
        (169, 164, Items, &all, Outside),
        (-1, 60, Items, &all, Outside),
        (195, 60, Items, &all, Outside),
        (9, 18, Items, &all, GridSlot(0)),
        (24, 33, Items, &all, GridSlot(0)),
        (25, 18, Items, &all, Empty),
        (168, 105, Items, &all, GridSlot(44)),
        (9, 112, SavedHotbars, &all, HotbarSlot(0)),
        (168, 127, Items, &all, HotbarSlot(8)),
        (175, 18, Items, &all, ScrollBar),
        (188, 129, Items, &all, ScrollBar),
        (189, 18, Items, &all, Empty),
        (82, 6, Search, &all, SearchBox),
        (161, 14, Search, &all, SearchBox),
        (82, 6, Items, &all, Empty),
        (54, 6, SurvivalInventory, &all, InventoryEntry(5)),
        (9, 54, SurvivalInventory, &all, InventoryEntry(9)),
        (9, 112, SurvivalInventory, &all, InventoryEntry(36)),
        (35, 20, SurvivalInventory, &all, InventoryEntry(45)),
        (188, 127, SurvivalInventory, &all, DestroySlot),
        (9, 18, SurvivalInventory, &all, Empty),
        (175, 18, SurvivalInventory, &all, Empty),
    ];
    for (x, y, selected, visible, hit) in cases {
        let pointer = GuiPoint::new(window.x + x, window.y + y);
        assert_eq!(
            CreativeGeometry::new(427, 240, tab_of(selected), 0, visible).hit(pointer),
            hit,
            "(left + {x}, top + {y}) in {selected:?}"
        );
    }
}

#[test]
fn the_hover_rectangle_gives_the_tab_title() {
    let all = CreativeTab::all().fold(VisibleTabs::always(), VisibleTabs::with);
    let always = VisibleTabs::always();
    let window = GuiPoint::new(10, 40);
    assert_eq!(
        CreativeGeometry::new(215, 216, BUILDING_BLOCKS, 0, &all).window(),
        window
    );
    let cases = [
        (0, -28, &all, Some(BUILDING_BLOCKS)),
        (25, 3, &all, Some(BUILDING_BLOCKS)),
        (26, -28, &all, None),
        (0, -29, &all, None),
        (0, 4, &all, None),
        (0, -28, &always, None),
        (171, 138, &all, Some(INVENTORY)),
        (171, 164, &all, None),
    ];
    for (x, y, visible, tab) in cases {
        let pointer = GuiPoint::new(window.x + x, window.y + y);
        assert_eq!(
            CreativeGeometry::new(215, 216, BUILDING_BLOCKS, 0, visible).tab_under(pointer),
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
        Some(rl!("minecraft:container/creative_inventory/scroller"))
    );
    assert_eq!(
        CreativeScroll::top(Search, 45)
            .thumb()
            .map(|thumb| thumb.sprite),
        Some(rl!(
            "minecraft:container/creative_inventory/scroller_disabled"
        ))
    );
    assert_eq!(CreativeScroll::top(SurvivalInventory, 100).thumb(), None);
}

fn visible_with_extras(with_base: bool, extra_count: usize) -> VisibleTabs {
    let base = if with_base {
        all_tabs()
    } else {
        VisibleTabs::always()
    };
    (0..extra_count)
        .filter_map(CreativeTab::custom)
        .fold(base, VisibleTabs::with)
}

#[test]
fn custom_tabs_paginate_after_default_left_tabs_and_keep_utility_tabs_pinned() {
    for (with_base, extra, expected_pages, has_controls) in [
        (true, 0, 1, false),
        (true, 1, 2, true),
        (true, 12, 3, true),
        (false, 3, 1, false),
        (false, 12, 2, true),
    ] {
        let visible = visible_with_extras(with_base, extra);
        assert_eq!(
            visible.page_count(),
            expected_pages,
            "base={with_base} extra={extra}"
        );
        let geometry = CreativeGeometry::new(427, 240, BUILDING_BLOCKS, 0, &visible);
        assert_eq!(
            geometry.page_controls().is_some(),
            has_controls,
            "base={with_base} extra={extra}"
        );
    }
    let visible = visible_with_extras(true, 12);
    let first_custom = CreativeTab::custom(0).unwrap();
    let twelfth_custom = CreativeTab::custom(11).unwrap();
    assert_eq!(visible.page_of(BUILDING_BLOCKS), Some(0));
    assert_eq!(visible.page_of(SEARCH), None);
    assert_eq!(visible.page_of(first_custom), Some(1));
    assert_eq!(visible.page_of(twelfth_custom), Some(2));
    assert_eq!(visible.first_tab_on_page(0), Some(BUILDING_BLOCKS));
    assert_eq!(visible.first_tab_on_page(1), Some(first_custom));
    assert_eq!(
        visible.first_tab_on_page(2),
        Some(CreativeTab::custom(10).unwrap())
    );
    assert_eq!(visible.page_of(CreativeTab::new(12).unwrap()), None);
    assert!(visible.is_shown_on_page(BUILDING_BLOCKS, 0));
    assert!(!visible.is_shown_on_page(BUILDING_BLOCKS, 1));
    assert!(visible.is_shown_on_page(SEARCH, 1));
    assert!(visible.is_shown_on_page(first_custom, 1));
}

#[test]
fn custom_tab_page_layout_and_hit_testing_agree() {
    let visible = visible_with_extras(true, 12);
    let first_custom = CreativeTab::custom(0).unwrap();
    let twelfth_custom = CreativeTab::custom(11).unwrap();
    let page0 = CreativeGeometry::new(427, 240, BUILDING_BLOCKS, 0, &visible);
    let c0 = page0.page_controls().expect("multi-page controls");
    assert!(!c0.can_prev() && c0.can_next());
    let win = page0.window();
    let single_page = all_tabs();
    let single_geo = CreativeGeometry::new(427, 240, BUILDING_BLOCKS, 0, &single_page);
    assert_eq!(
        single_geo.hit(GuiPoint::new(win.x + 5, win.y - 40)),
        CreativeHit::Outside
    );
    assert_eq!(
        page0.hit(GuiPoint::new(win.x + 5, win.y - 40)),
        CreativeHit::PrevPage
    );
    assert_eq!(
        page0.hit(GuiPoint::new(win.x + 180, win.y - 40)),
        CreativeHit::NextPage
    );
    let page1 = CreativeGeometry::new(427, 240, first_custom, 1, &visible);
    let c1 = page1.page_controls().expect("multi-page controls");
    assert!(c1.can_prev() && c1.can_next());
    let tabs_p1: Vec<_> = page1.tabs().collect();
    let expected_p1: Vec<_> = (0..5)
        .filter_map(CreativeTab::custom)
        .chain([SAVED_HOTBARS, SEARCH])
        .chain((5..10).filter_map(CreativeTab::custom))
        .chain([CreativeTab::new(12).unwrap(), INVENTORY])
        .collect();
    assert_eq!(
        tabs_p1.iter().map(|pic| pic.tab).collect::<Vec<_>>(),
        expected_p1
    );
    assert_eq!((tabs_p1[0].area.x, tabs_p1[0].area.y), (0, -28));
    assert_eq!(
        tabs_p1[0].sprite.path(),
        "container/creative_inventory/tab_top_selected_1"
    );
    assert_eq!((tabs_p1[7].area.x, tabs_p1[7].area.y), (0, 132));
    assert_eq!(
        page1.hit(GuiPoint::new(win.x + 5, win.y - 10)),
        CreativeHit::Tab(first_custom)
    );
    let page2 = CreativeGeometry::new(427, 240, twelfth_custom, 99, &visible);
    let c2 = page2.page_controls().expect("multi-page controls");
    assert_eq!(c2.page, 2);
    assert!(c2.can_prev() && !c2.can_next());
    let only_custom = VisibleTabs::always().with(first_custom);
    let only_custom_geo = CreativeGeometry::new(427, 240, first_custom, 0, &only_custom);
    assert_eq!(only_custom_geo.page_controls(), None);
    assert_eq!(
        only_custom_geo.tabs().next().map(|pic| pic.tab),
        Some(first_custom)
    );
}
