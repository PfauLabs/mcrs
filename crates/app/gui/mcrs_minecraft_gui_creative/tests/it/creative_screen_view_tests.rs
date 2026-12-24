use bevy::input::InputPlugin;
use bevy::math::{IRect, Rect};
use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_container_gesture::DragPreview;
use mcrs_minecraft_creative_geometry::CreativeTab;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_item::{ItemCommandsExt, ItemPlugin, StackCommandsExt};
use mcrs_minecraft_game_mode::{Abilities, GameMode};
use mcrs_minecraft_gui_screen::GuiScreenPlugin;
use mcrs_minecraft_inventory_client::CreativeScreen;
use mcrs_minecraft_inventory_drag::{DragEntry, DragKind, DragSplit};
use mcrs_minecraft_inventory_file::PlayerItems;
use mcrs_minecraft_item_icon::{IconSources, Overlays, StackOverlay, resolve};
use mcrs_minecraft_item_model::item_model_asset::DisplayContext;
use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_player_holders::{PlayerHolders, PlayerHoldersPlugin, restore_holders};
use mcrs_minecraft_resource::ResourceLocation;

use crate::creative_item_tooltip_tests::the_creative_screen_shows_the_item_tooltip_of_the_hovered_slot_with_the_creative_parts;
use crate::creative_screen_tests::VANILLA;
use crate::creative_test_app::{ATLAS, insert_gui_assets};
use mcrs_minecraft_gui_container::menu_screen_kind::MenuScreenKind;
use mcrs_minecraft_gui_creative::creative_screen_plugin::CreativeScreenPlugin;
use mcrs_minecraft_gui_creative::creative_screen_state::CreativeScreenState;
use mcrs_minecraft_gui_creative::creative_tab_content::CreativeTabContent;
use mcrs_minecraft_gui_fixtures::gui_test_assets::{MODELS, TABLE, corpus_language};
use mcrs_minecraft_gui_primitives::Tooltip;
use mcrs_minecraft_gui_scene::GuiConfig;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::SceneIcon;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_screen::FigurePlacement;
use mcrs_minecraft_gui_screen::ShowsFigure;
use mcrs_minecraft_gui_slots::ShownDragPreview;
use mcrs_minecraft_gui_slots::SlotIconPlugin;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;

const BUILDING_BLOCKS: usize = 0;
const SEARCH: usize = 6;
const OP_BLOCKS: usize = 12;
const SURVIVAL_INVENTORY: usize = 13;
const WINDOW: IVec2 = IVec2::new((427 - 195) / 2, (240 - 136) / 2);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Top,
    Bottom,
}

struct TabRow {
    row: Row,
    column: i32,
    x: i32,
    icon: &'static str,
}

const TABS: [TabRow; 14] = [
    tab(Row::Top, 0, 0, "minecraft:bricks"),
    tab(Row::Top, 1, 27, "minecraft:cyan_wool"),
    tab(Row::Top, 2, 54, "minecraft:grass_block"),
    tab(Row::Top, 3, 81, "minecraft:oak_sign"),
    tab(Row::Top, 4, 108, "minecraft:redstone"),
    tab(Row::Top, 5, 142, "minecraft:bookshelf"),
    tab(Row::Top, 6, 169, "minecraft:compass"),
    tab(Row::Bottom, 0, 0, "minecraft:diamond_pickaxe"),
    tab(Row::Bottom, 1, 27, "minecraft:netherite_sword"),
    tab(Row::Bottom, 2, 54, "minecraft:golden_apple"),
    tab(Row::Bottom, 3, 81, "minecraft:iron_ingot"),
    tab(Row::Bottom, 4, 108, "minecraft:creeper_spawn_egg"),
    tab(Row::Bottom, 5, 142, "minecraft:command_block"),
    tab(Row::Bottom, 6, 169, "minecraft:chest"),
];

const fn tab(row: Row, column: i32, x: i32, icon: &'static str) -> TabRow {
    TabRow {
        row,
        column,
        x,
        icon,
    }
}

impl TabRow {
    fn top(&self) -> bool {
        self.row == Row::Top
    }

    fn row_name(&self) -> &'static str {
        match self.row {
            Row::Top => "top",
            Row::Bottom => "bottom",
        }
    }

    fn sprite(&self, state: &str) -> (String, IRect) {
        let y = if self.top() { -28 } else { 132 };
        let min = WINDOW + IVec2::new(self.x, y);
        (
            format!(
                "container/creative_inventory/tab_{}_{state}_{}",
                self.row_name(),
                self.column + 1
            ),
            IRect::from_corners(min, min + IVec2::new(26, 32)),
        )
    }

    fn icon_origin(&self) -> IVec2 {
        let y = if self.top() { -19 } else { 139 };
        WINDOW + IVec2::new(self.x + 5, y)
    }
}

pub(crate) fn item(name: &str) -> Kind {
    let location = ResourceLocation::read(name).unwrap();
    Kind(TABLE.id(NameTable::Item, location).unwrap())
}

fn tab_icon(name: &str) -> SceneIcon {
    let stack = ItemStack::new(item(name), Count::new(1).unwrap());
    let view = StackWithTable::new(&stack, &*TABLE);
    let sources = IconSources {
        models: &MODELS,
        registries: None,
        links: None,
    };
    SceneIcon {
        icon: resolve(view, &sources, &ItemModelContext::new(DisplayContext::Gui)),
        overlay: StackOverlay {
            count: 1,
            durability: None,
        },
        overlays: Overlays::None,
    }
}

pub(crate) fn creative_app() -> App {
    let mut app = App::new();
    insert_gui_assets(app.world_mut());
    app.insert_resource::<ItemTable>(*TABLE)
        .add_plugins((
            GuiScreenPlugin,
            ItemPlugin,
            PlayerHoldersPlugin,
            SlotIconPlugin,
        ))
        .insert_resource(MODELS.clone())
        .insert_resource(GuiSize {
            width: 427,
            height: 240,
            scale: 1,
            framebuffer: UVec2::new(427, 240),
        })
        .insert_resource(GuiPointer::default())
        .insert_resource(CurrentRegistries::new(test_registries().clone()))
        .insert_resource(GuiConfig {
            scale: 1,
            ..GuiConfig::default()
        })
        .insert_resource(corpus_language().clone())
        .add_plugins((InputPlugin, CreativeScreenPlugin))
        .insert_resource(VANILLA.clone())
        .init_resource::<Time<Real>>();
    MenuScreenKind::require_screen_entries(&mut app);
    let world = app.world_mut();
    let player = world.spawn_empty().id();
    world
        .run_system_cached_with(restore_holders, (player, PlayerItems::default()))
        .unwrap();
    world.flush();
    world
        .entity_mut(player)
        .insert((LocalPlayer, Abilities::new(GameMode::Creative)));
    for slot in [39, 9, 0, 40] {
        let stack = ItemStack::new(item("minecraft:stone"), Count::new(1).unwrap());
        world.commands().spawn_stack(stack).put_at(player, slot);
        world.flush();
    }
    app
}

fn inventory_menu(world: &mut World) -> Entity {
    let mut players = world.query_filtered::<&Menus, With<LocalPlayer>>();
    players.single(world).unwrap().open().unwrap()
}

pub(crate) fn open_creative(world: &mut World) {
    let menu = inventory_menu(world);
    world.entity_mut(menu).insert(CreativeScreen);
}

fn close_creative(world: &mut World) {
    let menu = inventory_menu(world);
    world.entity_mut(menu).remove::<CreativeScreen>();
}

fn draw(app: &mut App) {
    let world = app.world_mut();
    for mut layer in world.query::<&mut GuiLayer>().iter_mut(world) {
        layer.redraw();
    }
    app.update();
}

fn creative_layer(app: &mut App) -> &GuiLayer {
    let world = app.world_mut();
    world.query::<&GuiLayer>().single(world).unwrap()
}

pub(crate) fn creative(
    app: &mut App,
    change: impl FnOnce(&mut CreativeScreenState, &CreativeTabContent),
) {
    let world = app.world_mut();
    world.resource_scope(|world, mut screen: Mut<CreativeScreenState>| {
        change(&mut screen, world.resource());
    });
}

struct DrawRow {
    name: &'static str,
    tab: usize,
    background: &'static str,
    thumb: Option<&'static str>,
    grid: bool,
    items: &'static [(i32, i32)],
    figure: Option<IRect>,
}

fn expected_sprites(row: &DrawRow, others: &[usize]) -> Vec<(String, IRect)> {
    let mut expected: Vec<(String, IRect)> = others
        .iter()
        .map(|index| TABS[*index].sprite("unselected"))
        .collect();
    if let Some(thumb) = row.thumb {
        let min = WINDOW + IVec2::new(175, 18);
        expected.push((
            thumb.to_owned(),
            IRect::from_corners(min, min + IVec2::new(12, 15)),
        ));
    }
    expected.push(TABS[row.tab].sprite("selected"));
    expected
}

fn creative_sprites(layer: &GuiLayer) -> Vec<(String, IRect)> {
    layer
        .quads()
        .iter()
        .filter_map(|quad| match quad {
            GuiQuad::Sprite { region, rect, .. }
                if region.starts_with("container/creative_inventory/") =>
            {
                Some(((*region).to_owned(), *rect))
            }
            _ => None,
        })
        .collect()
}

fn assert_figure(layer: &GuiLayer, row: &DrawRow) {
    let figures: Vec<IRect> = layer
        .quads()
        .iter()
        .filter_map(|quad| match quad {
            GuiQuad::Figure { rect } => Some(*rect),
            _ => None,
        })
        .collect();
    let expected: Vec<IRect> = row
        .figure
        .iter()
        .map(|rect| IRect::from_corners(WINDOW + rect.min, WINDOW + rect.max))
        .collect();
    assert_eq!(figures, expected, "{}: the figure rectangle", row.name);
}

fn assert_shown_figure(app: &mut App, row: &DrawRow) {
    let menu = inventory_menu(app.world_mut());
    assert_eq!(
        app.world().get::<ShowsFigure>(menu),
        Some(&ShowsFigure(row.figure.map(|rect| FigurePlacement {
            rect: IRect::from_corners(WINDOW + rect.min, WINDOW + rect.max),
            units_per_block: 20.0,
        }))),
        "{}: the figure placement",
        row.name
    );
}

fn icon_origins(layer: &GuiLayer) -> Vec<IVec2> {
    layer
        .quads()
        .iter()
        .filter_map(|quad| match quad {
            GuiQuad::Icon { origin, .. } => Some(*origin),
            _ => None,
        })
        .collect()
}

fn the_creative_screen_draws_the_tabs_the_background_and_the_slots_of_the_selected_tab() {
    let rows = [
        DrawRow {
            name: "a full items tab",
            tab: BUILDING_BLOCKS,
            background: "container/creative_inventory/tab_items",
            thumb: Some("container/creative_inventory/scroller"),
            grid: true,
            items: &[(9, 112)],
            figure: None,
        },
        DrawRow {
            name: "the survival inventory tab",
            tab: SURVIVAL_INVENTORY,
            background: "container/creative_inventory/tab_inventory",
            thumb: None,
            grid: false,
            items: &[(54, 6), (9, 54), (9, 112), (35, 20)],
            figure: Some(IRect::new(73, 6, 105, 49)),
        },
    ];
    for row in rows {
        let mut app = creative_app();
        open_creative(app.world_mut());
        draw(&mut app);
        creative(&mut app, |screen, content| {
            screen.select(CreativeTab::new(row.tab).expect("a creative tab"), content);
        });
        draw(&mut app);
        assert_shown_figure(&mut app, &row);
        let layer = creative_layer(&mut app);

        let image = ATLAS.layout.region(row.background).min.as_vec2();
        let texels: Vec<_> = layer
            .quads()
            .iter()
            .filter(|quad| matches!(quad, GuiQuad::Texels { .. }))
            .copied()
            .collect();
        assert_eq!(
            texels,
            [GuiQuad::Texels {
                rect: IRect::from_corners(WINDOW, WINDOW + IVec2::new(195, 136)),
                texels: Rect::from_corners(image, image + Vec2::new(195.0, 136.0)),
                color: WHITE,
            }],
            "{}: the background",
            row.name
        );

        assert_figure(layer, &row);

        let visible = |index: &usize| *index != OP_BLOCKS;
        let others: Vec<usize> = (0..TABS.len())
            .filter(visible)
            .filter(|index| *index != row.tab)
            .collect();
        assert_eq!(
            creative_sprites(layer),
            expected_sprites(&row, &others),
            "{}: the tab and thumb sprites",
            row.name
        );

        let mut origins: Vec<IVec2> = [row.tab]
            .iter()
            .chain(&others)
            .map(|index| TABS[*index].icon_origin())
            .collect();
        let tab_icons: Vec<SceneIcon> = [row.tab]
            .iter()
            .chain(&others)
            .map(|index| tab_icon(TABS[*index].icon))
            .collect();
        if row.grid {
            origins.extend(
                (0..45).map(|slot| WINDOW + IVec2::new(9 + 18 * (slot % 9), 18 + 18 * (slot / 9))),
            );
        }
        origins.extend(row.items.iter().map(|(x, y)| WINDOW + IVec2::new(*x, *y)));
        assert_eq!(
            icon_origins(layer),
            origins,
            "{}: the icon positions",
            row.name
        );
        assert_eq!(
            layer.icons().get(..tab_icons.len()),
            Some(tab_icons.as_slice()),
            "{}: the tab icons are their stacks",
            row.name
        );
        assert!(
            layer.icons()[tab_icons.len()..]
                .iter()
                .all(|icon| icon.overlays == Overlays::Stack),
            "{}: the grid stacks and the menu entries draw with their decorations",
            row.name
        );
    }
}

fn the_open_clears_the_search_and_the_scroll_and_keeps_the_tab() {
    let mut app = creative_app();
    let type_and_scroll = |screen: &mut CreativeScreenState, content: &CreativeTabContent| {
        screen.edit_search(content, |search| {
            search.insert("st");
        });
        screen.wheel(-1.0);
    };
    creative(&mut app, |screen, content| {
        screen.select(CreativeTab::new(SEARCH).expect("a creative tab"), content);
        type_and_scroll(screen, content);
    });
    draw(&mut app);
    let state = &app.world().resource::<CreativeScreenState>();
    assert_eq!(state.search_text(), "st", "no open while hidden");
    assert!(state.scroll() > 0.0, "the search result scrolls");

    open_creative(app.world_mut());
    draw(&mut app);
    let state = &app.world().resource::<CreativeScreenState>();
    assert_eq!(state.selected().index(), SEARCH, "the open keeps the tab");
    assert_eq!(state.search_text(), "", "the open clears the search");
    assert_eq!(state.scroll(), 0.0, "the open resets the scroll");

    creative(&mut app, type_and_scroll);
    draw(&mut app);
    let state = &app.world().resource::<CreativeScreenState>();
    assert_eq!(
        state.search_text(),
        "st",
        "a frame of a shown screen is not an open"
    );

    close_creative(app.world_mut());
    draw(&mut app);
    open_creative(app.world_mut());
    draw(&mut app);
    let state = &app.world().resource::<CreativeScreenState>();
    assert_eq!(state.search_text(), "", "each open clears the search");
}

fn a_steady_frame_over_a_tab_draws_its_title_without_allocation() {
    let mut app = creative_app();
    open_creative(app.world_mut());
    draw(&mut app);
    let (_, colored_blocks) = TABS[1].sprite("unselected");
    let world = app.world_mut();
    world
        .resource_mut::<GuiPointer>()
        .set_if_neq(GuiPointer::new(colored_blocks.center().as_dvec2()));
    let mut layers = world.query::<&mut GuiLayer>();
    let mut tooltips = world.query::<&mut Tooltip>();
    let mut frame = |world: &mut World| {
        for mut layer in layers.iter_mut(world) {
            layer.redraw();
        }
        for mut tooltip in tooltips.iter_mut(world) {
            tooltip.clear();
        }
        world.run_schedule(PostUpdate);
    };
    frame(world);
    frame(world);
    let before = mcrs_test_alloc::allocations();
    frame(world);
    let allocations = mcrs_test_alloc::allocations() - before;
    assert_eq!(allocations, 0, "the pointer stays over the same tab");
    let request = app
        .world()
        .try_query::<&Tooltip>()
        .unwrap()
        .single(app.world())
        .unwrap();
    let lines = request.lines().expect("the hovered tab shows its title");
    let title: Vec<&str> = lines
        .iter()
        .flatten()
        .map(|span| span.text.as_str())
        .collect();
    assert_eq!(title, ["Colored Blocks"]);
}

fn a_drag_over_the_hotbar_previews_the_split_and_the_rest_of_the_carried_stack() {
    let mut app = creative_app();
    let world = app.world_mut();
    let player = world
        .query_filtered::<&PlayerHolders, With<LocalPlayer>>()
        .single(world)
        .unwrap()
        .cursor;
    let stack = ItemStack::new(item("minecraft:stone"), Count::new(10).unwrap());
    world.commands().spawn_stack(stack).put_at(player, 0);
    world.flush();
    let mut drag = DragPreview::default();
    for index in [37, 38, 39] {
        drag.join(index, DragEntry { held: 0, cap: 64 });
    }
    drag.split(DragSplit {
        kind: DragKind::Split,
        count: 10,
        max: 64,
        size: 3,
    });
    let mut shown = ShownDragPreview::default();
    shown.show(&mut drag);
    world.insert_resource(shown);
    open_creative(world);
    let cursor = IVec2::new(400, 230);
    world
        .resource_mut::<GuiPointer>()
        .set_if_neq(GuiPointer::new(cursor.as_dvec2()));
    draw(&mut app);
    let layer = creative_layer(&mut app);
    let corners: Vec<IVec2> = (1..4)
        .map(|column| WINDOW + IVec2::new(9 + 18 * column, 112))
        .collect();
    let fills: Vec<IRect> = (layer.quads().iter())
        .filter_map(|quad| match quad {
            GuiQuad::Fill {
                rect,
                color: 0x80FF_FFFF,
            } => Some(*rect),
            _ => None,
        })
        .collect();
    let areas: Vec<IRect> = (corners.iter())
        .map(|corner| IRect::from_corners(*corner, *corner + 16))
        .collect();
    assert_eq!(fills, areas, "a white fill on each previewed hotbar entry");
    let drawn: Vec<(IVec2, u8)> = (layer.quads().iter())
        .filter_map(|quad| match *quad {
            GuiQuad::Icon { origin, index }
                if corners.contains(&origin) || origin == cursor - 8 =>
            {
                Some((origin, layer.icons()[index].overlay.count))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        drawn,
        vec![
            (corners[0], 3),
            (corners[1], 3),
            (corners[2], 3),
            (cursor - 8, 1)
        ],
        "3 in each previewed entry and 1 at the mouse"
    );
}

#[cfg(not(target_family = "wasm"))]
fn write_saved_hotbar_fixture(row: usize, stack: &ItemStack) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};

    use mcrs_minecraft_gui_creative::saved_hotbars::HOTBAR_SLOTS;
    use mcrs_minecraft_item_registries::registry_names::RegistryNames;
    use mcrs_minecraft_item_stack_saved::write_saved;
    use mcrs_minecraft_nbt::Nbt;
    use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};

    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir()
        .join(format!(
            "mcrs-saved-hotbars-view-{}-{id}",
            std::process::id()
        ))
        .join("hotbar.nbt");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let names = RegistryNames::new(test_registries(), &TABLE);
    let mut root = NbtCompound::new();
    root.put_int("DataVersion", mcrs_minecraft_core::VERSION.world_version);
    for index in 0..9 {
        let mut entries: Vec<NbtTag> = (0..HOTBAR_SLOTS)
            .map(|_| NbtTag::Compound(NbtCompound::new()))
            .collect();
        if index == row {
            entries[0] = NbtTag::Compound(write_saved(stack.as_template(), &names).unwrap());
        }
        root.put_list(&index.to_string(), entries);
    }
    std::fs::write(&path, Nbt::new(String::new(), root).write().unwrap()).unwrap();
    path
}

#[cfg(not(target_family = "wasm"))]
fn saved_hotbar_slot_origin(slot: i32) -> IVec2 {
    WINDOW + IVec2::new(9 + 18 * (slot % 9), 18 + 18 * (slot / 9))
}

#[cfg(not(target_family = "wasm"))]
fn drawn_grid_counts(layer: &GuiLayer) -> Vec<(IVec2, u8)> {
    layer
        .quads()
        .iter()
        .filter_map(|quad| match *quad {
            GuiQuad::Icon { origin, index }
                if origin.x >= WINDOW.x + 9
                    && origin.x < WINDOW.x + 9 + 9 * 18
                    && origin.y >= WINDOW.y + 18
                    && origin.y < WINDOW.y + 18 + 5 * 18 =>
            {
                Some((origin, layer.icons()[index].overlay.count))
            }
            _ => None,
        })
        .collect()
}

#[cfg(not(target_family = "wasm"))]
fn assert_saved_hotbar_tooltip(app: &mut App, slot: i32, expected: &[&str]) {
    use std::time::Duration;

    let center = saved_hotbar_slot_origin(slot) + IVec2::splat(8);
    app.world_mut()
        .resource_mut::<GuiPointer>()
        .set_if_neq(GuiPointer::new(center.as_dvec2()));
    for _ in 0..2 {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(Duration::from_millis(5));
        let mut tooltips = app.world_mut().query::<&mut Tooltip>();
        for mut tooltip in tooltips.iter_mut(app.world_mut()) {
            tooltip.clear();
        }
        app.update();
    }
    let request = app
        .world()
        .try_query::<&Tooltip>()
        .unwrap()
        .single(app.world())
        .unwrap();
    let lines: Vec<String> = request
        .lines()
        .expect("placeholder paper tooltip")
        .iter()
        .map(|line| line.iter().map(|span| span.text.as_str()).collect())
        .collect();
    assert_eq!(lines, expected);
}

#[cfg(not(target_family = "wasm"))]
fn assert_steady_frame_zero_allocs(app: &mut App, slot: i32) {
    let center = saved_hotbar_slot_origin(slot) + IVec2::splat(8);
    let world = app.world_mut();
    world
        .resource_mut::<GuiPointer>()
        .set_if_neq(GuiPointer::new(center.as_dvec2()));
    let mut layers = world.query::<&mut GuiLayer>();
    let mut tooltips = world.query::<&mut Tooltip>();
    let mut frame = |world: &mut World| {
        for mut layer in layers.iter_mut(world) {
            layer.redraw();
        }
        for mut tooltip in tooltips.iter_mut(world) {
            tooltip.clear();
        }
        world.run_schedule(PostUpdate);
    };
    frame(world);
    frame(world);
    let before = mcrs_test_alloc::allocations();
    frame(world);
    assert_eq!(
        mcrs_test_alloc::allocations() - before,
        0,
        "steady frame on saved hotbars tab"
    );
}

#[cfg(not(target_family = "wasm"))]
fn the_saved_hotbars_tab_loads_scrolls_shows_placeholder_tooltip_updates_live_and_draws_without_allocation()
 {
    use core::array;

    use bevy::app::TaskPoolPlugin;
    use mcrs_minecraft_gui_creative::saved_hotbars::{HOTBAR_SLOTS, SavedHotbars};
    use mcrs_minecraft_item_shape::Holds;
    use mcrs_minecraft_item_stack::CreativeSlotLock;

    let stone37 = ItemStack::new(item("minecraft:stone"), Count::new(37).unwrap());
    let dirt12 = ItemStack::new(item("minecraft:dirt"), Count::new(12).unwrap());
    let path = write_saved_hotbar_fixture(5, &stone37);
    let dir = path.parent().unwrap().to_path_buf();

    let mut app = creative_app();
    app.add_plugins(TaskPoolPlugin::default())
        .insert_resource(SavedHotbars::with_path(path));
    open_creative(app.world_mut());
    creative(&mut app, |screen, content| {
        screen.select(CreativeTab::new(5).unwrap(), content);
    });
    let mut loaded = false;
    for _ in 0..100_000 {
        app.update();
        let ready = app.world().resource::<SavedHotbars>().is_loaded()
            && app
                .world()
                .resource::<CreativeScreenState>()
                .grid_stack(0, app.world().resource::<CreativeTabContent>())
                .is_some();
        if ready {
            loaded = true;
            break;
        }
        std::thread::yield_now();
    }
    assert!(loaded, "saved hotbars tab loaded hotbar.nbt");
    draw(&mut app);

    let paper = item("minecraft:paper");
    for slot in 0_u16..45 {
        let stack = app
            .world()
            .resource::<CreativeScreenState>()
            .grid_stack(slot, app.world().resource::<CreativeTabContent>());
        if [0, 10, 20, 30, 40].contains(&slot) {
            let stack = stack.expect("diagonal placeholder paper");
            assert_eq!(stack.kind(), paper);
            let lock: Option<CreativeSlotLock> = Holds::get(&StackWithTable::new(stack, &*TABLE));
            assert!(lock.is_some());
        } else {
            assert!(stack.is_none(), "slot {slot} is empty");
        }
    }
    assert_eq!(
        drawn_grid_counts(creative_layer(&mut app)),
        [0, 10, 20, 30, 40].map(|slot| (saved_hotbar_slot_origin(slot), 1))
    );
    assert_saved_hotbar_tooltip(&mut app, 0, &["Save hotbar with C + 1"]);

    creative(&mut app, |screen, _| screen.wheel(-4.0));
    draw(&mut app);
    assert_eq!(
        drawn_grid_counts(creative_layer(&mut app)),
        [
            (saved_hotbar_slot_origin(4), 1),
            (saved_hotbar_slot_origin(9), 37),
            (saved_hotbar_slot_origin(24), 1),
            (saved_hotbar_slot_origin(34), 1),
            (saved_hotbar_slot_origin(44), 1),
        ]
    );

    let mut replacement: [Option<ItemStack>; HOTBAR_SLOTS] = array::from_fn(|_| None);
    replacement[0] = Some(dirt12.clone());
    app.world_mut().resource_mut::<SavedHotbars>().save_row(
        5,
        &replacement,
        test_registries(),
        &TABLE,
    );
    app.update();
    draw(&mut app);
    assert_eq!(
        app.world()
            .resource::<CreativeScreenState>()
            .grid_stack(9, app.world().resource::<CreativeTabContent>()),
        Some(&dirt12)
    );
    assert_eq!(
        drawn_grid_counts(creative_layer(&mut app)),
        [
            (saved_hotbar_slot_origin(4), 1),
            (saved_hotbar_slot_origin(9), 12),
            (saved_hotbar_slot_origin(24), 1),
            (saved_hotbar_slot_origin(34), 1),
            (saved_hotbar_slot_origin(44), 1),
        ]
    );

    assert_steady_frame_zero_allocs(&mut app, 9);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_creative_screen_draws_its_tabs_slots_tooltips_and_drag_and_resets_on_open() {
    the_creative_screen_draws_the_tabs_the_background_and_the_slots_of_the_selected_tab();
    the_open_clears_the_search_and_the_scroll_and_keeps_the_tab();
    a_steady_frame_over_a_tab_draws_its_title_without_allocation();
    a_drag_over_the_hotbar_previews_the_split_and_the_rest_of_the_carried_stack();
    the_creative_screen_shows_the_item_tooltip_of_the_hovered_slot_with_the_creative_parts();
    #[cfg(not(target_family = "wasm"))]
    the_saved_hotbars_tab_loads_scrolls_shows_placeholder_tooltip_updates_live_and_draws_without_allocation();
}
