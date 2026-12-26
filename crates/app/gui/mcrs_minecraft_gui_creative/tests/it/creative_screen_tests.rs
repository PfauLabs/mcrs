use std::sync::LazyLock;

use bevy::prelude::*;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_player::PermissionLevel;
use mcrs_minecraft_gui_fixtures::gui_test_assets::TABLE;
use mcrs_minecraft_gui_scene::GuiConfig;
use mcrs_minecraft_gui_scene::GuiPointer;

use mcrs_minecraft_client_session::{LastConfiguration, LocalPlayer};
use mcrs_minecraft_creative_content::OperatorCondition;
use mcrs_minecraft_creative_content::SearchQuery;
use mcrs_minecraft_creative_geometry::CreativeTab;
use mcrs_minecraft_creative_geometry::CreativeTabKind;
use mcrs_minecraft_creative_report::CreativeReport;
use mcrs_minecraft_engine_inventory_menu::MenuOf;
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_inventory_client::CreativeScreen;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_tooltip::EnchantmentTooltips;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::{EnabledFeatures, rl};

use mcrs_minecraft_gui_creative::creative_screen_plugin::CreativeScreenPlugin;
use mcrs_minecraft_gui_creative::creative_screen_state::CreativeScreenState;
use mcrs_minecraft_gui_creative::creative_search_index::CreativeSearchIndex;
use mcrs_minecraft_gui_creative::creative_tab_content::CreativeInputs;
use mcrs_minecraft_gui_creative::creative_tab_content::CreativeTabContent;
use mcrs_minecraft_gui_creative::loaded_creative_report::LoadedCreativeReport;
use mcrs_minecraft_gui_fixtures::gui_test_assets::corpus_language;
use mcrs_minecraft_gui_scene::GuiSize;

const BUILDING_BLOCKS: CreativeTab = tab(0);
const COLORED_BLOCKS: CreativeTab = tab(1);
const SAVED_HOTBARS: CreativeTab = tab(5);
const SEARCH: CreativeTab = tab(6);
const INGREDIENTS: CreativeTab = tab(10);
const OP_BLOCKS: CreativeTab = tab(12);
const SURVIVAL_INVENTORY: CreativeTab = tab(13);

const fn tab(index: usize) -> CreativeTab {
    match CreativeTab::new(index) {
        Some(tab) => tab,
        None => panic!("the creative tabs hold the index"),
    }
}

static ENCHANTMENTS: LazyLock<EnchantmentTooltips> = LazyLock::new(|| {
    EnchantmentTooltips::new(test_registries(), |name, error| {
        panic!("the description of {name} does not resolve: {error}")
    })
});

static REPORT: LazyLock<LoadedCreativeReport> = LazyLock::new(LoadedCreativeReport::embedded);

pub(crate) static VANILLA: LazyLock<CreativeTabContent> =
    LazyLock::new(|| vanilla(OperatorCondition::NotMet));

fn vanilla(operator: OperatorCondition) -> CreativeTabContent {
    built(shipped_report(), &EnabledFeatures::default(), operator)
}

fn shipped_report() -> &'static CreativeReport {
    (REPORT.0.as_ref()).expect("the stored creative report parses")
}

fn built(
    report: &CreativeReport,
    enabled_features: &EnabledFeatures,
    operator: OperatorCondition,
) -> CreativeTabContent {
    CreativeTabContent::build(CreativeInputs {
        report: Some(report),
        registries: test_registries(),
        items: &TABLE,
        enchantments: &ENCHANTMENTS,
        language: Some(corpus_language()),
        enabled_features,
        operator,
    })
}

fn report_with<'a>(item_features: &str, tab_list: impl Fn(&str) -> &'a str) -> CreativeReport {
    let tabs: Vec<String> = CreativeTab::all()
        .filter(|tab| tab.kind() == CreativeTabKind::Items)
        .map(|tab| {
            let id = tab.id().to_string();
            let list = tab_list(&id);
            format!(
                r#""{id}": {{ "needs_operator": false, "tab_list": [{list}], "search_list": [] }}"#
            )
        })
        .collect();
    let report = format!(
        r#"{{ "item_features": {item_features}, "tabs": {{ {} }} }}"#,
        tabs.join(", ")
    );
    CreativeReport::read(report.as_bytes()).expect("the report parses")
}

fn sized(building_blocks: usize) -> CreativeTabContent {
    let names = test_registries()
        .names_of(rl!("minecraft:item"))
        .expect("the item registry exists");
    let stacks: Vec<String> = names
        .iter()
        .filter(|name| name.as_location() != "minecraft:air")
        .take(building_blocks)
        .map(|name| format!(r#"{{ "id": "{name}" }}"#))
        .collect();
    assert_eq!(
        stacks.len(),
        building_blocks,
        "the registry has enough items"
    );
    let stacks = stacks.join(", ");
    let report = report_with("{}", |tab| match tab {
        "minecraft:building_blocks" => &stacks,
        _ => "",
    });
    built(
        &report,
        &EnabledFeatures::default(),
        OperatorCondition::NotMet,
    )
}

fn opened(content: &CreativeTabContent) -> CreativeScreenState {
    let mut state = CreativeScreenState::default();
    state.content_changed(content);
    state.open(content);
    state
}

fn item_of(stack: &ItemStack) -> String {
    TABLE
        .name(NameTable::Item, stack.kind().0)
        .map(|name| name.to_string())
        .unwrap_or_default()
}

fn assert_scroll(actual: f64, expected: f64, case: &str) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{case}: the scroll offset {actual} is not {expected}"
    );
}

struct ScrollRow {
    len: usize,
    wheel: &'static [f64],
    scroll: f64,
    slots: &'static [(u16, Option<usize>)],
}

fn the_wheel_scrolls_by_rows_only_when_the_content_exceeds_the_grid() {
    let rows = [
        ScrollRow {
            len: 45,
            wheel: &[-1.0],
            scroll: 0.0,
            slots: &[(0, Some(0)), (44, Some(44))],
        },
        ScrollRow {
            len: 46,
            wheel: &[-1.0],
            scroll: 1.0,
            slots: &[(0, Some(9)), (36, Some(45)), (37, None)],
        },
        ScrollRow {
            len: 100,
            wheel: &[-1.0],
            scroll: 1.0 / 7.0,
            slots: &[(0, Some(9))],
        },
        ScrollRow {
            len: 100,
            wheel: &[-10.0],
            scroll: 1.0,
            slots: &[(0, Some(63)), (36, Some(99)), (37, None), (45, None)],
        },
        ScrollRow {
            len: 100,
            wheel: &[-1.0, 2.0],
            scroll: 0.0,
            slots: &[(0, Some(0))],
        },
    ];
    for row in rows {
        let content = sized(row.len);
        let mut state = opened(&content);
        for vertical in row.wheel {
            state.wheel(*vertical);
        }
        let case = format!("{} stacks, wheel {:?}", row.len, row.wheel);
        assert_scroll(state.scroll(), row.scroll, &case);
        let list = content.tab_list(BUILDING_BLOCKS);
        for (slot, index) in row.slots {
            let expected = index.and_then(|index| list.get(index));
            let shown = state.grid_stack(*slot, &content);
            let same = shown == expected;
            assert!(
                same,
                "{case}: grid slot {slot}: {shown:?}, expected {expected:?}"
            );
        }
    }
}

struct ChangeRow {
    before: usize,
    wheel: f64,
    after: usize,
    first_shown: usize,
    scroll: f64,
}

fn a_change_of_the_content_keeps_the_first_visible_row() {
    let rows = [
        ChangeRow {
            before: 100,
            wheel: -3.0,
            after: 200,
            first_shown: 27,
            scroll: 3.0 / 18.0,
        },
        ChangeRow {
            before: 100,
            wheel: -3.0,
            after: 46,
            first_shown: 9,
            scroll: 1.0,
        },
        ChangeRow {
            before: 100,
            wheel: -7.0,
            after: 100,
            first_shown: 63,
            scroll: 1.0,
        },
        ChangeRow {
            before: 100,
            wheel: -3.0,
            after: 40,
            first_shown: 0,
            scroll: 0.0,
        },
    ];
    for row in rows {
        let before = sized(row.before);
        let after = sized(row.after);
        let mut state = opened(&before);
        state.wheel(row.wheel);
        state.content_changed(&after);
        let case = format!("{} to {} stacks", row.before, row.after);
        assert_eq!(
            state.selected(),
            BUILDING_BLOCKS,
            "{case}: the selected tab"
        );
        let shown = state.grid_stack(0, &after);
        let expected = after.tab_list(BUILDING_BLOCKS).get(row.first_shown);
        assert_eq!(
            shown, expected,
            "{case}: the first grid slot shows {shown:?}, expected {expected:?}"
        );
        assert_scroll(state.scroll(), row.scroll, &case);
    }
}

struct SelectRow {
    name: &'static str,
    steps: fn(&mut CreativeScreenState, &CreativeTabContent),
    selected: CreativeTab,
    text: &'static str,
}

fn a_selection_resets_the_scroll_and_the_search_text() {
    let rows = [
        SelectRow {
            name: "another items tab",
            steps: |state, content| {
                state.select(SEARCH, content);
                state.edit_search(content, |search| {
                    search.insert("st");
                });
                state.select(BUILDING_BLOCKS, content);
            },
            selected: BUILDING_BLOCKS,
            text: "",
        },
        SelectRow {
            name: "the search tab again",
            steps: |state, content| {
                state.select(SEARCH, content);
                state.edit_search(content, |search| {
                    search.insert("st");
                });
                state.wheel(-1.0);
                state.select(SEARCH, content);
            },
            selected: SEARCH,
            text: "st",
        },
        SelectRow {
            name: "the same items tab",
            steps: |state, content| {
                state.wheel(-3.0);
                state.select(BUILDING_BLOCKS, content);
            },
            selected: BUILDING_BLOCKS,
            text: "",
        },
        SelectRow {
            name: "an open keeps the tab and clears the search",
            steps: |state, content| {
                state.select(SEARCH, content);
                state.edit_search(content, |search| {
                    search.insert("st");
                });
                state.open(content);
            },
            selected: SEARCH,
            text: "",
        },
        SelectRow {
            name: "the saved hotbars tab",
            steps: |state, content| {
                state.wheel(-3.0);
                state.select(SAVED_HOTBARS, content);
            },
            selected: SAVED_HOTBARS,
            text: "",
        },
        SelectRow {
            name: "the hidden operator tab",
            steps: |state, content| {
                state.select(OP_BLOCKS, content);
            },
            selected: BUILDING_BLOCKS,
            text: "",
        },
    ];
    for row in rows {
        let mut state = opened(&VANILLA);
        (row.steps)(&mut state, &VANILLA);
        assert_eq!(
            state.selected(),
            row.selected,
            "{}: the selected tab",
            row.name
        );
        assert_eq!(
            state.search_text(),
            row.text,
            "{}: the search text",
            row.name
        );
        assert_scroll(state.scroll(), 0.0, row.name);
    }
}

struct SearchRow {
    text: &'static str,
    found: &'static [&'static str],
    not_found: &'static [&'static str],
}

fn the_search_text_filters_the_search_list_by_name_id_and_tag() {
    let rows = [
        SearchRow {
            text: "",
            found: &["minecraft:stone", "minecraft:diamond_sword"],
            not_found: &[],
        },
        SearchRow {
            text: "DiaMond",
            found: &["minecraft:diamond_sword", "minecraft:diamond"],
            not_found: &["minecraft:stone"],
        },
        SearchRow {
            text: "diamond_sword",
            found: &[],
            not_found: &["minecraft:diamond_sword"],
        },
        SearchRow {
            text: "minecraft:sword",
            found: &["minecraft:diamond_sword", "minecraft:iron_sword"],
            not_found: &["minecraft:diamond"],
        },
        SearchRow {
            text: "random",
            found: &["minecraft:painting"],
            not_found: &["minecraft:stone"],
        },
        SearchRow {
            text: "#swords",
            found: &["minecraft:diamond_sword", "minecraft:iron_sword"],
            not_found: &["minecraft:diamond", "minecraft:stone"],
        },
    ];
    for row in rows {
        let mut state = opened(&VANILLA);
        state.select(SEARCH, &VANILLA);
        state.wheel(-5.0);
        state.edit_search(&VANILLA, |search| {
            search.insert(row.text);
        });
        let view = state.content(&VANILLA);
        let shown: Vec<String> = (0..view.len())
            .filter_map(|index| view.get(index))
            .map(item_of)
            .collect();
        for item in row.found {
            assert!(
                shown.iter().any(|shown| shown == item),
                "{:?} finds {item}",
                row.text
            );
        }
        for item in row.not_found {
            assert!(
                !shown.iter().any(|shown| shown == item),
                "{:?} does not find {item}",
                row.text
            );
        }
        if !row.text.is_empty() {
            assert_scroll(state.scroll(), 0.0, row.text);
        }
    }
}

fn the_search_finds_a_player_head_by_the_name_of_its_player() {
    let id = TABLE
        .id(NameTable::Item, rl!("minecraft:player_head"))
        .expect("the player head is an item");
    let head = ItemStack::new(Kind(id), Count::new(1).expect("a count above 0"));
    let mut template = head.clone().into_template();
    template.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        ComponentType(DataComponentType::Profile.id().number()),
        [&[0, 1, 5][..], b"Steve", &[0, 0, 0, 0, 0, 0]].concat(),
    )));
    let named = ItemStack::normalize(template, &*TABLE);
    let index = CreativeSearchIndex::build(
        vec![named, head],
        &TABLE,
        test_registries(),
        &ENCHANTMENTS,
        Some(corpus_language()),
    );
    let query = SearchQuery::new("steve");
    assert!(index.matches(0, &query), "the named head is found");
    assert!(!index.matches(1, &query), "a head without a profile is not");
}

fn an_empty_tab_is_hidden() {
    let only_building_blocks = sized(10);
    let visible = only_building_blocks.visible_tabs();
    for (tab, shown) in [
        (BUILDING_BLOCKS, true),
        (COLORED_BLOCKS, false),
        (SAVED_HOTBARS, true),
        (SEARCH, true),
        (OP_BLOCKS, false),
        (SURVIVAL_INVENTORY, true),
    ] {
        assert_eq!(visible.contains(tab), shown, "tab {}", tab.index());
    }
}

fn creative_session() -> App {
    let mut app = App::new();
    app.add_plugins(CreativeScreenPlugin)
        .insert_resource(CurrentRegistries::new(test_registries().clone()))
        .insert_resource::<ItemTable>(*TABLE)
        .insert_resource(corpus_language().clone())
        .insert_resource(GuiConfig {
            scale: 1,
            ..GuiConfig::default()
        })
        .init_resource::<GuiSize>()
        .init_resource::<GuiPointer>()
        .init_resource::<Time<Real>>()
        .init_resource::<ClientOptions>();
    app.world_mut().spawn(LastConfiguration::default());
    app
}

fn open_creative_screen(app: &mut App) -> (Entity, Entity) {
    let world = app.world_mut();
    let player = world
        .spawn((LocalPlayer, Abilities::new(GameMode::Creative)))
        .id();
    let menu = world.spawn((MenuOf(player), CreativeScreen)).id();
    (player, menu)
}

fn enable(app: &mut App, features: EnabledFeatures) {
    let world = app.world_mut();
    world
        .query::<&mut LastConfiguration>()
        .single_mut(world)
        .expect("the session has one connection")
        .enabled_features = features;
}

#[test]
fn the_plugin_shows_the_operator_tab_only_with_the_permission_and_the_option() {
    let mut app = creative_session();
    let (player, menu) = open_creative_screen(&mut app);
    app.world_mut()
        .entity_mut(player)
        .insert(PermissionLevel::GAMEMASTERS);
    app.update();
    let content = app.world().resource::<CreativeTabContent>();
    assert!(
        !content.visible_tabs().contains(OP_BLOCKS),
        "the option off hides the tab from an operator"
    );
    let search_without_operator = content.search_hits(&SearchQuery::new("")).count();

    app.world_mut()
        .resource_mut::<ClientOptions>()
        .map_unchanged(|options| &mut options.operator_items_tab)
        .set_if_neq(true);
    app.update();
    let content = app.world().resource::<CreativeTabContent>();
    assert!(
        content.visible_tabs().contains(OP_BLOCKS),
        "an operator in creative with the option on sees the tab"
    );
    assert!(
        content.search_hits(&SearchQuery::new("")).count() > search_without_operator,
        "the search list holds the operator stacks only with the condition"
    );
    select(&mut app, OP_BLOCKS);
    assert_eq!(
        app.world().resource::<CreativeScreenState>().selected(),
        OP_BLOCKS
    );

    app.world_mut()
        .entity_mut(player)
        .insert(PermissionLevel(0));
    app.update();
    let content = app.world().resource::<CreativeTabContent>();
    assert!(
        !content.visible_tabs().contains(OP_BLOCKS),
        "a deop hides the tab"
    );
    let screen = app.world().resource::<CreativeScreenState>();
    assert_eq!(
        screen.selected(),
        BUILDING_BLOCKS,
        "the deop moves the selection"
    );

    app.world_mut()
        .entity_mut(player)
        .insert(PermissionLevel::GAMEMASTERS);
    app.update();
    select(&mut app, OP_BLOCKS);
    app.world_mut().entity_mut(menu).remove::<CreativeScreen>();
    app.update();
    for level in [PermissionLevel(0), PermissionLevel::GAMEMASTERS] {
        app.world_mut().entity_mut(player).insert(level);
        app.update();
    }
    app.world_mut().entity_mut(menu).insert(CreativeScreen);
    app.update();
    assert_eq!(
        app.world().resource::<CreativeScreenState>().selected(),
        OP_BLOCKS,
        "a deop and a reop while the screen is closed keep the last tab"
    );
}

fn select(app: &mut App, tab: CreativeTab) {
    app.world_mut()
        .resource_scope(|world, mut screen: Mut<CreativeScreenState>| {
            screen.select(tab, world.resource::<CreativeTabContent>());
        });
}

#[test]
fn enabled_features_gate_items_and_rebuild_on_change() {
    let report = report_with(
        r#"{ "minecraft:emerald": ["minecraft:trade_rebalance"] }"#,
        |tab| match tab {
            "minecraft:building_blocks" => r#"{ "id": "minecraft:stone" }"#,
            "minecraft:ingredients" => r#"{ "id": "minecraft:emerald" }"#,
            _ => "",
        },
    );
    let mut app = creative_session();
    app.insert_resource(LoadedCreativeReport(Some(report)));
    open_creative_screen(&mut app);
    app.update();
    assert!(
        !app.world()
            .resource::<CreativeTabContent>()
            .visible_tabs()
            .contains(INGREDIENTS),
        "default vanilla features hide gated tab"
    );

    enable(
        &mut app,
        EnabledFeatures::from_iter([
            EnabledFeatures::VANILLA.to_buf(),
            rl!("minecraft:trade_rebalance").to_buf(),
        ]),
    );
    app.update();
    assert!(
        app.world()
            .resource::<CreativeTabContent>()
            .visible_tabs()
            .contains(INGREDIENTS),
        "enabling feature flag reveals gated tab"
    );
    select(&mut app, INGREDIENTS);
    assert_eq!(
        app.world().resource::<CreativeScreenState>().selected(),
        INGREDIENTS
    );

    let registries = app.world_mut().remove_resource::<CurrentRegistries>();
    app.update();
    assert_eq!(
        app.world().resource::<CreativeScreenState>().selected(),
        INGREDIENTS,
        "a new configuration phase keeps the selected tab"
    );
    app.insert_resource(registries.expect("the registries were set"));

    enable(&mut app, EnabledFeatures::default());
    app.update();
    assert!(
        !app.world()
            .resource::<CreativeTabContent>()
            .visible_tabs()
            .contains(INGREDIENTS),
        "a set without the flag hides the gated tab"
    );
    assert_eq!(
        app.world().resource::<CreativeScreenState>().selected(),
        BUILDING_BLOCKS,
        "emptied selected tab falls back to building blocks"
    );
}

#[test]
fn empty_enabled_features_selects_building_blocks_with_empty_content() {
    let empty_content = built(
        shipped_report(),
        &EnabledFeatures::from_iter([]),
        OperatorCondition::NotMet,
    );
    assert!(
        !empty_content.visible_tabs().contains(BUILDING_BLOCKS),
        "an empty set hides the building blocks tab"
    );
    assert!(
        empty_content.visible_tabs().contains(SEARCH),
        "an empty set keeps the search tab"
    );

    let mut fresh = CreativeScreenState::default();
    fresh.open(&empty_content);
    assert_eq!(fresh.selected(), BUILDING_BLOCKS);
    assert!(
        fresh.content(&empty_content).is_empty(),
        "a screen that opens with an empty set shows no items"
    );

    let mut active = opened(&VANILLA);
    assert_eq!(active.selected(), BUILDING_BLOCKS);
    active.content_changed(&empty_content);
    assert_eq!(active.selected(), BUILDING_BLOCKS);
    assert!(
        active.content(&empty_content).is_empty(),
        "an open screen shows no items after the set becomes empty"
    );
}

#[test]
fn the_creative_screen_state_scrolls_selects_and_searches_its_content() {
    the_wheel_scrolls_by_rows_only_when_the_content_exceeds_the_grid();
    a_change_of_the_content_keeps_the_first_visible_row();
    a_selection_resets_the_scroll_and_the_search_text();
    the_search_text_filters_the_search_list_by_name_id_and_tag();
    the_search_finds_a_player_head_by_the_name_of_its_player();
    an_empty_tab_is_hidden();
}
