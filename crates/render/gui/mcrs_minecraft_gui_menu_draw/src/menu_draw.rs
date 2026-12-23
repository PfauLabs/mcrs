use bevy::math::{IRect, IVec2};
use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_widget::{Widget, WidgetPlacement};
use mcrs_minecraft_gui_geometry::TOOLTIP_WRAP_WIDTH;

use crate::leaf_draw::draw_leaf;
use crate::scroll_area_draw::draw_scroll_area;
use mcrs_minecraft_font::{Font, Wrap, wrap};
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_atlas::GuiTextureId;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_primitives::tile_texture;
use mcrs_minecraft_gui_primitives::{LineGap, Tooltip};
use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::QuadSink;
use mcrs_minecraft_gui_scene::gui_clock;
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_gui_screen::WorldShown;

const BACKGROUND_TILE: i32 = 32;
const SEPARATOR_HEIGHT: i32 = 2;

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Screen, 1), Tooltip)]
pub struct MenuLayer;

type ShownLayer<'w, 's> = Single<
    'w,
    's,
    (
        Option<&'static mut Menu>,
        &'static mut GuiLayer,
        &'static mut Tooltip,
    ),
    (With<TopScreen>, With<MenuLayer>),
>;

pub fn draw_menu(
    menu: &Menu,
    world: WorldShown,
    now_ms: u64,
    size: GuiSize,
    atlas: &GuiAtlasLayout,
    font: &Font,
    out: &mut impl QuadSink,
) -> bool {
    draw_separators(menu, world, size, atlas, out);
    let shown = menu.widgets.iter().filter(|widget| {
        widget.visible && menu.widgets.placement(widget) == WidgetPlacement::Screen
    });
    let mut scrolls = false;
    for widget in shown {
        scrolls |= draw_widget(menu, world, widget, now_ms, atlas, font, out);
    }
    scrolls
}

pub(crate) fn draw_widget(
    menu: &Menu,
    world: WorldShown,
    widget: &Widget,
    now_ms: u64,
    atlas: &GuiAtlasLayout,
    font: &Font,
    out: &mut impl QuadSink,
) -> bool {
    if widget.kind().is_scroll_container() {
        draw_scroll_area(menu, world, widget, now_ms, atlas, font, out)
    } else {
        draw_leaf(menu, widget, now_ms, atlas, font, out)
    }
}

pub fn request_menu_tooltip(menu: &mut Menu, now_ms: u64, font: &Font, tooltip: &mut Tooltip) {
    let Some(request) = menu.widgets.tooltip(now_ms) else {
        return;
    };
    let Some(entry) = menu
        .tooltips
        .iter()
        .find(|entry| entry.widget == request.widget)
    else {
        return;
    };
    tooltip.request_widget(request, menu.widgets.focused(), LineGap::Uniform, |lines| {
        wrap(&entry.text, TOOLTIP_WRAP_WIDTH, Wrap::Tooltip, font, lines);
    });
}

#[cfg_attr(mcrs_lint, mcrs::alloc_sites(6))]
pub(crate) fn draw(
    top: Option<ShownLayer>,
    mut covered: Query<(&mut GuiLayer, &mut Tooltip), (With<MenuLayer>, Without<TopScreen>)>,
    atlas: Option<Res<GuiAtlasLayout>>,
    font: Option<Res<Font>>,
    time: Res<Time<Real>>,
    size: Res<GuiSize>,
    world: Res<WorldShown>,
) {
    for (mut layer, mut tooltip) in &mut covered {
        if layer.due(u64::MAX) {
            layer.redraw();
        }
        if tooltip.lines().is_some() {
            tooltip.clear();
        }
    }
    let Some(top) = top else {
        return;
    };
    let (menu, mut layer, mut tooltip) = top.into_inner();
    let mut out = layer.redraw();
    tooltip.clear();
    let (Some(mut menu), Some(atlas), Some(font)) = (menu, atlas, font) else {
        return;
    };
    let now_ms = gui_clock(&time);
    let scrolls = draw_menu(&menu, *world, now_ms, *size, &atlas, &font, &mut out);
    if scrolls {
        layer.redraw_at(now_ms);
    }
    if let Some(at) = menu.widgets.next_redraw_ms(now_ms) {
        layer.redraw_at(at);
    }
    let menu = menu.bypass_change_detection();
    request_menu_tooltip(menu, now_ms, &font, &mut tooltip);
}

fn draw_separators(
    menu: &Menu,
    world: WorldShown,
    size: GuiSize,
    atlas: &GuiAtlasLayout,
    out: &mut impl QuadSink,
) {
    let Some(separators) = menu.separators else {
        return;
    };
    let (header, footer) = match world {
        WorldShown::Hidden => (GuiTextureId::HeaderSeparator, GuiTextureId::FooterSeparator),
        WorldShown::Shown => (
            GuiTextureId::InworldHeaderSeparator,
            GuiTextureId::InworldFooterSeparator,
        ),
    };
    let tops = [
        separators.header_height.map(|height| (header, height - 2)),
        Some((footer, size.height - separators.footer_height)),
    ];
    for (texture, top) in tops.into_iter().flatten() {
        let rect = IRect::new(0, top, size.width, top + SEPARATOR_HEIGHT);
        let tile = IVec2::new(BACKGROUND_TILE, SEPARATOR_HEIGHT);
        tile_texture(atlas, texture, rect, IVec2::new(0, top), tile, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_client_widget::GuiKey;
    use mcrs_minecraft_client_widget::{
        GuiInput, Overflow, TooltipDelay as Delay, WidgetKind, Widgets,
    };
    use mcrs_minecraft_edit_box::{EditBox, EditBoxLook};
    use mcrs_minecraft_font::Span;
    use mcrs_minecraft_gui_atlas::GuiSpriteId;
    use mcrs_minecraft_gui_fixtures::gui_test_assets::corpus_font;
    use mcrs_minecraft_gui_geometry::{GuiExtent, GuiPoint, GuiRect};
    use mcrs_minecraft_gui_menu::WidgetTooltip;
    use mcrs_minecraft_gui_primitives::draw_sprite;
    use mcrs_minecraft_gui_primitives::shadow_color;
    use mcrs_minecraft_gui_scene::GuiQuad;
    use mcrs_minecraft_gui_scene::WHITE;
    use mcrs_minecraft_widget_kernel::KeyModifiers;
    use mcrs_minecraft_widget_kernel::{Slider, WidgetId};

    const GUI: GuiSize = GuiSize {
        width: 320,
        height: 240,
        scale: 2,
        framebuffer: UVec2::new(640, 480),
    };

    fn menu(widget: Widget, mouse: GuiPoint) -> Menu {
        let input = GuiInput::new(GuiPoint::new(-100, -100));
        let mut widgets = Widgets::new(GuiExtent::new(GUI.width, GUI.height), input);
        widgets.push(widget).unwrap();
        widgets.mouse_move(mouse);
        Menu::new(widgets)
    }

    mod jar {

        use mcrs_minecraft_gui_fixtures::gui_test_assets::ATLAS;

        use super::*;

        fn quads(menu: &Menu) -> Vec<GuiQuad> {
            let mut quads = Vec::new();
            draw_menu(
                menu,
                WorldShown::Hidden,
                0,
                GUI,
                &ATLAS.layout,
                corpus_font(),
                &mut quads,
            );
            quads
        }

        fn each_state_of_a_button_and_a_slider_draws_its_sprites_and_caption_colour() {
            let button = GuiRect::new(10, 20, 150, 20);
            let slider = GuiRect::new(10, 50, 150, 20);
            let handle = GuiRect::new(81, 50, 8, 20);
            let away = GuiPoint::new(300, 200);
            let on_button = GuiPoint::new(20, 25);
            let on_slider = GuiPoint::new(20, 55);
            let (white, grey) = (0xFFFF_FFFF, 0xFFA0_A0A0);
            let half = || WidgetKind::Slider(Slider::continuous(0.5));
            let cases = [
                (
                    WidgetKind::Button,
                    button,
                    true,
                    away,
                    vec![(GuiSpriteId::Button, button)],
                    white,
                ),
                (
                    WidgetKind::Button,
                    button,
                    true,
                    on_button,
                    vec![(GuiSpriteId::ButtonHighlighted, button)],
                    white,
                ),
                (
                    WidgetKind::Button,
                    button,
                    false,
                    on_button,
                    vec![(GuiSpriteId::ButtonDisabled, button)],
                    grey,
                ),
                (
                    half(),
                    slider,
                    true,
                    away,
                    vec![
                        (GuiSpriteId::Slider, slider),
                        (GuiSpriteId::SliderHandle, handle),
                    ],
                    white,
                ),
                (
                    half(),
                    slider,
                    true,
                    on_slider,
                    vec![
                        (GuiSpriteId::Slider, slider),
                        (GuiSpriteId::SliderHandleHighlighted, handle),
                    ],
                    white,
                ),
                (
                    half(),
                    slider,
                    false,
                    on_slider,
                    vec![
                        (GuiSpriteId::Slider, slider),
                        (GuiSpriteId::SliderHandle, handle),
                    ],
                    grey,
                ),
            ];
            for (case, (kind, rect, active, mouse, sprites, colour)) in
                cases.into_iter().enumerate()
            {
                let mut widget = Widget::new(WidgetId(1), rect, "Done".into(), kind);
                widget.active = active;
                let quads = quads(&menu(widget, mouse));
                let mut expected = Vec::new();
                for (id, at) in sprites {
                    draw_sprite(
                        &ATLAS.layout.sprite(id),
                        IRect::new(at.x, at.y, at.right(), at.bottom()),
                        &mut expected,
                    );
                }
                assert_eq!(quads[..expected.len()], expected[..], "case {case}");
                let colours: Vec<u32> = quads[expected.len()..]
                    .iter()
                    .filter_map(|quad| match quad {
                        GuiQuad::Glyph { color, .. } => Some(*color),
                        _ => None,
                    })
                    .collect();
                assert!(!colours.is_empty(), "case {case}");
                assert!(
                    colours
                        .iter()
                        .all(|c| *c == colour || *c == shadow_color(colour)),
                    "case {case}: {colours:x?}"
                );
            }
        }

        fn edit_box_quads(
            id: WidgetId,
            rect: GuiRect,
            border: bool,
            act: fn(&mut Widgets),
            now_ms: u64,
        ) -> Vec<GuiQuad> {
            let look = if border {
                EditBoxLook::Form
            } else {
                EditBoxLook::Chat
            };
            let mut edit = EditBox::new(look);
            edit.set("ab");
            let widget = Widget::new(id, rect, String::new(), WidgetKind::EditBox(edit));
            let mut menu = menu(widget, GuiPoint::new(300, 200));
            act(&mut menu.widgets);
            let mut quads = Vec::new();
            draw_menu(
                &menu,
                WorldShown::Hidden,
                now_ms,
                GUI,
                &ATLAS.layout,
                corpus_font(),
                &mut quads,
            );
            quads
        }

        fn an_edit_box_draws_its_frame_cursor_and_selection_by_state_and_blink() {
            const BOX: WidgetId = WidgetId(1);
            let rect = GuiRect::new(10, 20, 150, 20);
            let (tx, ty) = (14, 26);
            let text = 0xFFE0_E0E0;
            let after_a = tx + corpus_font().str_width("a");
            let after_end = tx + corpus_font().str_width("ab") + 1;
            let underscore = [
                GuiQuad::Glyph {
                    pen: Vec2::new((after_end + 1) as f32, (ty + 1) as f32),
                    glyph: '_',
                    image: corpus_font().glyph('_').image.unwrap(),
                    color: shadow_color(text),
                    style: mcrs_minecraft_font::GlyphStyle::default(),
                    scale: 1.0,
                },
                GuiQuad::Glyph {
                    pen: Vec2::new((after_end) as f32, (ty) as f32),
                    glyph: '_',
                    image: corpus_font().glyph('_').image.unwrap(),
                    color: text,
                    style: mcrs_minecraft_font::GlyphStyle::default(),
                    scale: 1.0,
                },
            ];
            let bar = GuiQuad::Fill {
                rect: IRect::new(after_a, ty - 1, after_a + 1, ty + 10),
                color: text,
            };
            let highlight = GuiQuad::Highlight {
                rect: IRect::new(tx - 1, ty - 1, after_end, ty + 10),
                invert: true,
            };
            let idle: fn(&mut Widgets) = |_| {};
            let focus: fn(&mut Widgets) = |widgets| {
                widgets.focus_initial(Some(BOX), 0, &mut Vec::new());
            };
            let focus_left: fn(&mut Widgets) = |widgets| {
                widgets.focus_initial(Some(BOX), 0, &mut Vec::new());
                let width = |text: &str| corpus_font().str_width(text);
                widgets.key_press(GuiKey::Left, KeyModifiers::NONE, 0, &width, &mut Vec::new());
            };
            let focus_all: fn(&mut Widgets) = |widgets| {
                widgets.focus_initial(Some(BOX), 0, &mut Vec::new());
                widgets.select_all();
            };
            const FIELD: Option<GuiSpriteId> = Some(GuiSpriteId::TextField);
            const LIT: Option<GuiSpriteId> = Some(GuiSpriteId::TextFieldHighlighted);
            let cases = [
                (false, idle, 0, None, vec![]),
                (true, idle, 0, FIELD, vec![]),
                (true, focus, 0, LIT, underscore.to_vec()),
                (true, focus, 300, LIT, vec![]),
                (true, focus_left, 0, LIT, vec![bar]),
                (true, focus_left, 300, LIT, vec![]),
                (
                    true,
                    focus_all,
                    0,
                    LIT,
                    [highlight].into_iter().chain(underscore).collect(),
                ),
                (true, focus_all, 300, LIT, vec![highlight]),
            ];
            for (case, (border, act, now_ms, frame, parts)) in cases.into_iter().enumerate() {
                let quads = edit_box_quads(BOX, rect, border, act, now_ms);
                let mut expected = Vec::new();
                if let Some(id) = frame {
                    draw_sprite(
                        &ATLAS.layout.sprite(id),
                        IRect::new(rect.x, rect.y, rect.right(), rect.bottom()),
                        &mut expected,
                    );
                }
                assert_eq!(quads[..expected.len()], expected[..], "case {case}");
                let drawn: Vec<GuiQuad> = quads[expected.len()..]
                    .iter()
                    .filter(|quad| match quad {
                        GuiQuad::Glyph { glyph, .. } => *glyph == '_',
                        GuiQuad::Fill { .. } | GuiQuad::Highlight { .. } => true,
                        _ => false,
                    })
                    .copied()
                    .collect();
                assert_eq!(drawn, parts, "case {case}");
            }
        }

        fn a_text_wider_than_its_limit_is_cut_before_an_ellipsis() {
            let limit = corpus_font().str_width("Opt...");
            let kind = WidgetKind::Text {
                max_width: Some(limit),
                overflow: Overflow::Cut,
            };
            let widget = Widget::new(
                WidgetId(1),
                GuiRect::new(0, 0, limit, 9),
                "Options".into(),
                kind,
            );
            let text: String = quads(&menu(widget, GuiPoint::new(0, 0)))
                .iter()
                .filter_map(|quad| match quad {
                    GuiQuad::Glyph {
                        glyph,
                        color: WHITE,
                        ..
                    } => Some(*glyph),
                    _ => None,
                })
                .collect();
            assert_eq!(text, "Opt...");
        }

        fn a_widget_tooltip_shows_only_after_its_delay() {
            let mut widget = Widget::new(
                WidgetId(1),
                GuiRect::new(10, 20, 150, 20),
                "Done".into(),
                WidgetKind::Button,
            );
            widget.tooltip = Some(Delay { delay_ms: 500 });
            let mut menu = menu(widget, GuiPoint::new(20, 25));
            menu.tooltips.push(WidgetTooltip {
                widget: WidgetId(1),
                text: vec![Span::new("Saves the options", WHITE)],
            });
            let mut tooltip = Tooltip::default();
            let shown = [1000, 1499, 1500].map(|now_ms| {
                tooltip.clear();
                request_menu_tooltip(&mut menu, now_ms, corpus_font(), &mut tooltip);
                tooltip.lines().is_some()
            });
            assert_eq!(shown, [false, false, true]);
        }

        #[test]
        fn the_menu_widgets_draw_their_sprites_text_tooltips_and_scroll_areas() {
            each_state_of_a_button_and_a_slider_draws_its_sprites_and_caption_colour();
            an_edit_box_draws_its_frame_cursor_and_selection_by_state_and_blink();
            a_text_wider_than_its_limit_is_cut_before_an_ellipsis();
            a_widget_tooltip_shows_only_after_its_delay();
            crate::menu_draw_plugin::tests::the_caret_of_a_focused_edit_box_blinks_without_any_input();
            crate::scroll_area_draw::tests::jar::an_option_list_draws_the_rows_in_its_clip_then_the_thumb_of_its_offset();
            crate::scroll_area_draw::tests::jar::selected_row_outline_is_white_while_focused_then_grey();
            crate::tab_bar_draw::tests::jar::each_tab_at_427_draws_the_sprite_of_its_state_in_its_rectangle();
            crate::edit_box_draw::tests::runs_split_the_visible_text_and_clip_to_it();
        }
    }
}
