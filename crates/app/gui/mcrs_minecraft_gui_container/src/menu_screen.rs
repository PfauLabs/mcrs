use bevy::math::{IRect, IVec2};
use bevy::prelude::Entity;
use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_container_gesture::DragPreview;
use mcrs_minecraft_gui_geometry::{GuiPoint, GuiRect};
use mcrs_minecraft_inventory_drag::EntryPreview;
use mcrs_minecraft_item::slots;
use mcrs_minecraft_item_icon::{Overlays, StackOverlay};
use mcrs_minecraft_menu_geometry::MenuGeometry;

use crate::menu_label_text::MenuLabelText;
use mcrs_minecraft_font::Font;
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_item_icon::ItemIcons;
use mcrs_minecraft_gui_item_icon::SlotIcon;
use mcrs_minecraft_gui_primitives::draw_background;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::QuadSink;
use mcrs_minecraft_gui_scene::{GuiQuad, sprite};
use mcrs_minecraft_gui_slots::MenuStacks;

const RECIPE_BOOK_BUTTON: GuiRect = GuiRect::new(104, 61, 20, 18);
const DRAG_FILL: u32 = 0x80FF_FFFF;

pub const SLOT_HIGHLIGHT_BACK: &str = "container/slot_highlight_back";
pub const SLOT_HIGHLIGHT_FRONT: &str = "container/slot_highlight_front";
const RECIPE_BOOK: &str = "recipe_book/button";
const RECIPE_BOOK_HIGHLIGHTED: &str = "recipe_book/button_highlighted";
const HIGHLIGHT_INSET: i32 = 4;
const HIGHLIGHT_SIZE: i32 = 24;
const EMPTY_ICONS: [(u16, &str); 5] = [
    (slots::ARMOR_HEAD, "container/slot/helmet"),
    (slots::ARMOR_CHEST, "container/slot/chestplate"),
    (slots::ARMOR_LEGS, "container/slot/leggings"),
    (slots::ARMOR_FEET, "container/slot/boots"),
    (slots::OFFHAND, "container/slot/shield"),
];

pub fn empty_icon(menu: u16) -> Option<&'static str> {
    EMPTY_ICONS
        .iter()
        .find_map(|&(slot, icon)| (slot == menu).then_some(icon))
}

pub fn highlight_sprite(at: IVec2, region: &'static str) -> GuiQuad {
    sprite(at - HIGHLIGHT_INSET, IVec2::splat(HIGHLIGHT_SIZE), region)
}

pub fn slot_sprites() -> impl Iterator<Item = &'static str> {
    EMPTY_ICONS
        .into_iter()
        .map(|(_, icon)| icon)
        .chain([SLOT_HIGHLIGHT_BACK, SLOT_HIGHLIGHT_FRONT])
}

pub(crate) const RECIPE_BOOK_SPRITES: [&str; 2] = [RECIPE_BOOK, RECIPE_BOOK_HIGHLIGHTED];

pub(crate) fn recipe_book_button(corner: GuiPoint) -> GuiRect {
    RECIPE_BOOK_BUTTON.offset(corner)
}

#[derive(Clone, Copy, Debug)]
pub struct MenuContents<'a> {
    pub stacks: &'a MenuStacks,
    pub drag: &'a DragPreview,
    pub size: GuiSize,
    pub cursor: IVec2,
    pub figure: Option<IRect>,
}

pub fn menu_screen(
    layer: &mut GuiLayer,
    geometry: MenuGeometry,
    contents: MenuContents,
    labels: &MenuLabelText,
    atlas: &GuiAtlasLayout,
    font: &Font,
    icon_of: impl Fn(Entity) -> Option<SlotIcon>,
) {
    let MenuContents {
        stacks,
        drag,
        size,
        cursor,
        figure,
    } = contents;
    let corner = geometry.window(size.width, size.height);
    let top_left = corner.ivec2();
    let pointer = GuiPoint::new(cursor.x, cursor.y);
    let inventory = geometry.is_inventory();
    let mut out = layer.redraw();
    for part in geometry.background() {
        if let Some(region) = atlas.find_background(part.texture) {
            draw_background(region, top_left, part, &mut out);
        }
    }
    if let Some(rect) = figure {
        out.push(GuiQuad::Figure { rect });
    }
    if inventory {
        recipe_book(&mut out, corner, pointer);
    }
    if let Some(positions) = geometry.labels() {
        labels.draw(font, top_left, &geometry, positions, &mut out);
    }
    let clicked = geometry.clicked_at(corner, pointer);
    let highlight = match clicked {
        Clicked::Entry(index) => geometry
            .entry_area(index)
            .map(|area| top_left + IVec2::new(area.x, area.y)),
        Clicked::Outside | Clicked::Nowhere => None,
    };
    if let Some(at) = highlight {
        layer.push(highlight_sprite(at, SLOT_HIGHLIGHT_BACK));
    }
    for entry in geometry.entries() {
        let at = top_left + entry.corner.ivec2();
        let empty = empty_icon(entry.index).filter(|_| inventory);
        draw_entry(layer, at, entry.index, stacks, drag, empty, &icon_of);
    }
    if let Some(at) = highlight {
        layer.push(highlight_sprite(at, SLOT_HIGHLIGHT_FRONT));
    }
    let carried = stacks.carried().and_then(&icon_of);
    draw_carried(layer, carried, drag, cursor);
}

pub fn draw_entry(
    layer: &mut GuiLayer,
    at: IVec2,
    index: u16,
    stacks: &MenuStacks,
    drag: &DragPreview,
    empty: Option<&'static str>,
    icon_of: impl Fn(Entity) -> Option<SlotIcon>,
) {
    if let Some(preview) = drag.entry(index)
        && let Some(carried) = stacks.carried()
    {
        draw_previewed_entry(layer, at, preview, icon_of(carried));
        return;
    }
    match stacks.get(index) {
        Some(stack) => {
            if let Some(slot) = icon_of(stack) {
                ItemIcons::draw_icon(layer, at, slot.icon, slot.overlay, Overlays::Stack);
            }
        }
        None => {
            if let Some(icon) = empty {
                layer.push(sprite(at, IVec2::splat(16), icon));
            }
        }
    }
}

fn draw_previewed_entry(
    layer: &mut GuiLayer,
    at: IVec2,
    preview: EntryPreview,
    carried: Option<SlotIcon>,
) {
    layer.push(GuiQuad::Fill {
        rect: IRect::from_corners(at, at + 16),
        color: DRAG_FILL,
    });
    if let Some(slot) = carried {
        let (count, overlays) = match preview {
            EntryPreview::Fits(count) => (count, Overlays::Stack),
            EntryPreview::Capped(count) => (count, Overlays::Capped),
        };
        let overlay = StackOverlay {
            count,
            ..slot.overlay
        };
        ItemIcons::draw_icon(layer, at, slot.icon, overlay, overlays);
    }
}

pub fn draw_carried(
    layer: &mut GuiLayer,
    carried: Option<SlotIcon>,
    drag: &DragPreview,
    cursor: IVec2,
) {
    if let Some(slot) = carried {
        let count = drag.cursor().unwrap_or(slot.overlay.count);
        if count != 0 {
            let overlay = StackOverlay {
                count,
                ..slot.overlay
            };
            let at = cursor - 8;
            ItemIcons::draw_icon(layer, at, slot.icon, overlay, Overlays::Stack);
        }
    }
}

fn recipe_book(out: &mut impl QuadSink, corner: GuiPoint, pointer: GuiPoint) {
    let button = recipe_book_button(corner);
    let button_area = IRect::new(button.x, button.y, button.right(), button.bottom());
    out.push(sprite(
        button_area.min,
        button_area.size(),
        if button.contains_point(pointer) {
            RECIPE_BOOK_HIGHLIGHTED
        } else {
            RECIPE_BOOK
        },
    ));
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use crate::container_test_app::ATLAS;
    use bevy::app::App;
    use bevy::math::{Rect, UVec2, Vec2};
    use mcrs_minecraft_engine_inventory_menu::MenuParts;
    use mcrs_minecraft_engine_inventory_menu::MenuTitle;
    use mcrs_minecraft_engine_inventory_menu::Menus;
    use mcrs_minecraft_engine_item::ItemCommandsExt;
    use mcrs_minecraft_engine_item::ItemPlugin;
    use mcrs_minecraft_engine_item::StackCommandsExt;
    use mcrs_minecraft_engine_slots::Slots;
    use mcrs_minecraft_gui_fixtures::gui_test_assets::corpus_font;
    use mcrs_minecraft_gui_fixtures::gui_test_assets::corpus_language;
    use mcrs_minecraft_gui_scene::WHITE;
    use mcrs_minecraft_inventory_drag::DragEntry;
    use mcrs_minecraft_inventory_drag::DragKind;
    use mcrs_minecraft_inventory_drag::DragSplit;
    use mcrs_minecraft_inventory_file::PlayerItems;
    use mcrs_minecraft_inventory_menu::MenuLayout;
    use mcrs_minecraft_item_icon::IconSources;

    use mcrs_minecraft_item_stack::Count;
    use mcrs_minecraft_item_stack::ItemStack;
    use mcrs_minecraft_item_stack::Kind;
    use mcrs_minecraft_item_table::StackWithTable;
    use mcrs_minecraft_menu_key::menu_keys::MenuType;
    use mcrs_minecraft_player_holders::PlayerHolders;
    use mcrs_minecraft_player_holders::PlayerHoldersPlugin;
    use mcrs_minecraft_player_holders::restore_holders;
    use mcrs_minecraft_resource::{ResourceLocation, rl};

    use crate::container_screen::inventory_window_corner;
    use mcrs_minecraft_gui_scene::GuiSize;
    use mcrs_minecraft_text::Text;

    use super::*;
    use crate::menu_label_text::LABEL_COLOR;
    use mcrs_minecraft_gui_fixtures::gui_test_assets::{MODELS, TABLE};
    use mcrs_minecraft_gui_scene::GuiBand;

    const SIZE: GuiSize = GuiSize {
        width: 427,
        height: 240,
        scale: 2,
        framebuffer: UVec2::new(854, 480),
    };

    static ICON: LazyLock<SlotIcon> = LazyLock::new(|| {
        let location = ResourceLocation::read("minecraft:stone").unwrap();
        let kind = Kind(TABLE.id(location).unwrap());
        let stack = ItemStack::new(kind, Count::new(1).unwrap());
        let view = StackWithTable::new(&stack, &*TABLE);
        let sources = IconSources {
            models: &MODELS,
            registries: None,
            links: None,
        };
        SlotIcon::of(view, &sources)
    });

    enum Place {
        Cursor,
        CraftResult,
        CraftGrid(u16),
        Player(u16),
        Container(u16),
    }

    fn stacks(container: Option<MenuType>, filled: &[Place]) -> MenuStacks {
        let mut app = App::new();
        app.insert_resource(*TABLE)
            .add_plugins((ItemPlugin, PlayerHoldersPlugin));
        let world = app.world_mut();
        let player = world.spawn_empty().id();
        world
            .run_system_cached_with(restore_holders, (player, PlayerItems::default()))
            .unwrap();
        world.flush();
        let chest = world.spawn(Slots::new(27)).id();
        let holders = *world.get::<PlayerHolders>(player).unwrap();
        let (layout, parts) = match container {
            None => {
                let menu = world.get::<Menus>(player).unwrap().iter().next().unwrap();
                (
                    world.get::<MenuLayout>(menu).unwrap().clone(),
                    *world.get::<MenuParts>(menu).unwrap(),
                )
            }
            Some(kind) => (
                MenuLayout::of(kind).unwrap(),
                MenuParts::new([chest, player]).unwrap(),
            ),
        };
        for place in filled {
            let (holder, index) = match place {
                Place::Cursor => (holders.cursor, 0),
                Place::CraftResult => (holders.craft_result, 0),
                Place::CraftGrid(index) => (holders.craft_grid, *index),
                Place::Player(index) => (player, *index),
                Place::Container(index) => (chest, *index),
            };
            let stack = ItemStack::new(Kind(0), Count::new(1).unwrap());
            let world = app.world_mut();
            world.commands().spawn_stack(stack).put_at(holder, index);
            world.flush();
        }
        let mut stacks = MenuStacks::default();
        stacks.collect(&layout, &parts, holders.cursor, |slot| {
            app.world()
                .get::<Slots>(slot.holder)?
                .get(usize::from(slot.index))
        });
        stacks
    }

    fn filled(stacks: &MenuStacks) -> Vec<Option<u16>> {
        let entries = (0..100).filter(|&index| stacks.get(index).is_some());
        entries
            .map(Some)
            .chain(stacks.carried().map(|_| None))
            .collect()
    }

    #[test]
    fn the_menu_stacks_follow_the_vanilla_menu_layout() {
        let chest = Some(MenuType::Generic9x3);
        let placed = [
            (None, Place::CraftResult, Some(0)),
            (None, Place::CraftGrid(0), Some(1)),
            (None, Place::CraftGrid(3), Some(4)),
            (None, Place::Player(39), Some(5)),
            (None, Place::Player(36), Some(8)),
            (None, Place::Player(9), Some(9)),
            (None, Place::Player(35), Some(35)),
            (None, Place::Player(0), Some(36)),
            (None, Place::Player(8), Some(44)),
            (None, Place::Player(40), Some(45)),
            (None, Place::Cursor, None),
            (chest, Place::Container(26), Some(26)),
            (chest, Place::Player(9), Some(27)),
            (chest, Place::Player(0), Some(54)),
            (chest, Place::Cursor, None),
        ];
        for (container, place, menu) in placed {
            assert_eq!(filled(&stacks(container, &[place])), vec![menu]);
        }
    }

    fn items(out: &[GuiQuad]) -> Vec<IVec2> {
        out.iter()
            .filter_map(|quad| match quad {
                GuiQuad::Icon { origin, .. } => Some(*origin),
                _ => None,
            })
            .collect()
    }

    fn texels(out: &[GuiQuad]) -> Vec<(IRect, Rect)> {
        out.iter()
            .filter_map(|quad| match quad {
                GuiQuad::Texels { rect, texels, .. } => Some((*rect, *texels)),
                _ => None,
            })
            .collect()
    }

    fn label_origins(out: &[GuiQuad]) -> Vec<IVec2> {
        let mut origins: Vec<IVec2> = Vec::new();
        for quad in out {
            if let GuiQuad::Glyph { pen, color, .. } = quad {
                assert_eq!(*color, LABEL_COLOR, "the labels draw in dark grey");
                let pen = pen.as_ivec2();
                if origins.last().is_none_or(|last| last.y != pen.y) {
                    origins.push(pen);
                }
            }
        }
        origins
    }

    fn a_drag_of_ten_over_three_empty_entries_previews_three_and_caps_the_small_one() {
        let table = stacks(None, &[Place::Cursor]);
        let carried = table.carried().unwrap();
        let mut drag = DragPreview::default();
        for (index, cap) in [(9, 64), (10, 64), (11, 2)] {
            drag.join(index, DragEntry { held: 0, cap });
        }
        drag.split(DragSplit {
            kind: DragKind::Split,
            count: 10,
            max: 64,
            size: 3,
        });
        let cursor = IVec2::new(300, 200);
        let mut layer = GuiLayer::new(GuiBand::Screen, 0);
        menu_screen(
            &mut layer,
            MenuGeometry::INVENTORY,
            MenuContents {
                stacks: &table,
                drag: &drag,
                size: SIZE,
                cursor,
                figure: None,
            },
            &MenuLabelText::default(),
            &ATLAS.layout,
            corpus_font(),
            |stack| (stack == carried).then_some(*ICON),
        );
        let out = &layer.quads();
        let top_left = inventory_window_corner(SIZE);
        let corners: Vec<IVec2> = (9..12)
            .map(|index| {
                let area = MenuGeometry::INVENTORY.entry_area(index).unwrap();
                top_left + IVec2::new(area.x, area.y)
            })
            .collect();
        let fills: Vec<IRect> = (out.iter())
            .filter_map(|quad| match quad {
                GuiQuad::Fill {
                    rect,
                    color: 0x80FF_FFFF,
                } => Some(*rect),
                _ => None,
            })
            .collect();
        let entry_areas: Vec<IRect> = (corners.iter())
            .map(|corner| IRect::from_corners(*corner, *corner + 16))
            .collect();
        assert_eq!(fills, entry_areas, "a white fill on each previewed entry");
        let drawn: Vec<(IVec2, u8, Overlays)> = (out.iter())
            .filter_map(|quad| match *quad {
                GuiQuad::Icon { origin, index } => {
                    let entry = layer.icons()[index];
                    Some((origin, entry.overlay.count, entry.overlays))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            drawn,
            vec![
                (corners[0], 3, Overlays::Stack),
                (corners[1], 3, Overlays::Stack),
                (corners[2], 2, Overlays::Capped),
                (cursor - 8, 2, Overlays::Stack),
            ],
            "3 in each entry that fits, 2 capped in the small one and 2 at the mouse"
        );
    }

    fn a_chest_screen_draws_the_background_labels_and_stacks_of_its_menu_type() {
        let table = stacks(
            Some(MenuType::Generic9x3),
            &[Place::Container(0), Place::Player(0), Place::Cursor],
        );
        let mut labels = MenuLabelText::default();
        labels.write(Some(&MenuTitle(Text::plain("Chest"))), corpus_language());
        let geometry =
            MenuGeometry::of_layout(&MenuLayout::of(MenuType::Generic9x3).unwrap()).unwrap();
        let top_left = IVec2::new((427 - 176) / 2, (240 - 168) / 2);
        let cursor = top_left + IVec2::new(8 + 3, 18 + 3);
        let mut layer = GuiLayer::new(GuiBand::Screen, 0);
        menu_screen(
            &mut layer,
            geometry,
            MenuContents {
                stacks: &table,
                drag: &DragPreview::default(),
                size: SIZE,
                cursor,
                figure: None,
            },
            &labels,
            &ATLAS.layout,
            corpus_font(),
            |_| Some(*ICON),
        );
        let out = &layer.quads();

        let image = ATLAS
            .layout
            .region("textures/gui/container/generic_54.png")
            .min
            .as_vec2();
        assert_eq!(
            texels(out),
            vec![
                (
                    IRect::from_corners(top_left, top_left + IVec2::new(176, 71)),
                    Rect::from_corners(image, image + Vec2::new(176.0, 71.0)),
                ),
                (
                    IRect::from_corners(
                        top_left + IVec2::new(0, 71),
                        top_left + IVec2::new(176, 167)
                    ),
                    Rect::from_corners(
                        image + Vec2::new(0.0, 126.0),
                        image + Vec2::new(176.0, 222.0)
                    ),
                ),
            ],
            "the two parts of generic_54 touch"
        );
        assert_eq!(
            label_origins(out),
            vec![top_left + IVec2::new(8, 6), top_left + IVec2::new(8, 74)],
            "the title and the inventory label"
        );
        assert_eq!(
            items(out),
            vec![
                top_left + IVec2::new(8, 18),
                top_left + IVec2::new(8, 143),
                cursor - 8
            ],
            "the container slot 0, P[0], then the carried stack"
        );
        assert!(
            out.contains(&sprite(
                top_left + IVec2::new(4, 14),
                IVec2::new(24, 24),
                "container/slot_highlight_back"
            )),
            "the back highlight marks the container slot under the cursor"
        );
        assert!(
            !out.iter().any(|quad| matches!(
                quad,
                GuiQuad::Figure { .. }
                    | GuiQuad::Sprite {
                        region: "recipe_book/button",
                        ..
                    }
            )),
            "the figure and the recipe book button are parts of the inventory screen only"
        );
    }

    #[test]
    fn the_menu_screen_previews_a_drag_and_draws_a_chest() {
        a_drag_of_ten_over_three_empty_entries_previews_three_and_caps_the_small_one();
        a_chest_screen_draws_the_background_labels_and_stacks_of_its_menu_type();
    }

    #[test]
    fn the_container_background_scales_as_a_fraction_of_the_sheet() {
        let geometry =
            MenuGeometry::of_layout(&MenuLayout::of(MenuType::Generic9x3).unwrap()).unwrap();
        let parts: Vec<_> = geometry.background().collect();
        let top_left = IVec2::new(5, 7);
        for (origin, side, expected) in [
            (
                IVec2::new(10, 20),
                512,
                [
                    GuiQuad::Texels {
                        rect: IRect::from_corners(top_left, top_left + IVec2::new(176, 71)),
                        texels: Rect::from_corners(Vec2::new(10.0, 20.0), Vec2::new(362.0, 162.0)),
                        color: WHITE,
                    },
                    GuiQuad::Texels {
                        rect: IRect::from_corners(
                            top_left + IVec2::new(0, 71),
                            top_left + IVec2::new(176, 167),
                        ),
                        texels: Rect::from_corners(Vec2::new(10.0, 272.0), Vec2::new(362.0, 464.0)),
                        color: WHITE,
                    },
                ],
            ),
            (
                IVec2::new(40, 50),
                16,
                [
                    GuiQuad::Texels {
                        rect: IRect::from_corners(top_left, top_left + IVec2::new(176, 71)),
                        texels: Rect::from_corners(Vec2::new(40.0, 50.0), Vec2::new(51.0, 54.4375)),
                        color: WHITE,
                    },
                    GuiQuad::Texels {
                        rect: IRect::from_corners(
                            top_left + IVec2::new(0, 71),
                            top_left + IVec2::new(176, 167),
                        ),
                        texels: Rect::from_corners(
                            Vec2::new(40.0, 57.875),
                            Vec2::new(51.0, 63.875),
                        ),
                        color: WHITE,
                    },
                ],
            ),
        ] {
            let region = IRect::from_corners(origin, origin + IVec2::splat(side));
            let mut quads = Vec::new();
            for part in &parts {
                draw_background(region, top_left, *part, &mut quads);
            }
            assert_eq!(quads, expected, "side {side}");
        }
        let unknown = rl!("minecraft:textures/gui/container/unknown.png");
        assert_eq!(ATLAS.layout.find_background(unknown), None);
    }
}
