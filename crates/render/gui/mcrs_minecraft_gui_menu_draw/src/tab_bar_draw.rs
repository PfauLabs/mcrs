use bevy::math::{IRect, IVec2};
use mcrs_minecraft_client_widget::{TabSprite, Widget, WidgetKind};
use mcrs_minecraft_widget_kernel::TabBar;

use mcrs_minecraft_font::{Font, GlyphStyle};
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_atlas::GuiSpriteId;
use mcrs_minecraft_gui_atlas::GuiTextureId;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_primitives::Shadow;
use mcrs_minecraft_gui_primitives::draw_sprite;
use mcrs_minecraft_gui_primitives::draw_str;
use mcrs_minecraft_gui_primitives::tile_texture;
use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_gui_scene::QuadSink;

const HEADER_TILE: i32 = 16;
const BACKGROUND_TILE: i32 = 32;

pub(crate) fn draw_tab_bar(
    menu: &Menu,
    widget: &Widget,
    now_ms: u64,
    atlas: &GuiAtlasLayout,
    font: &Font,
    out: &mut impl QuadSink,
) -> bool {
    let WidgetKind::TabBar(bar) = widget.kind() else {
        return false;
    };
    let screen_width = menu.widgets.screen().width;
    let rect = widget.rect();
    let rect = IRect::new(rect.x, rect.y, rect.right(), rect.bottom());
    let header = IRect::new(0, rect.min.y, screen_width, rect.max.y);
    let tile = IVec2::splat(HEADER_TILE);
    tile_texture(
        atlas,
        GuiTextureId::TabHeaderBackground,
        header,
        IVec2::ZERO,
        tile,
        out,
    );
    for separator in TabBar::separators(widget.rect(), screen_width) {
        let separator = IRect::new(
            separator.x,
            separator.y,
            separator.right(),
            separator.bottom(),
        );
        let tile = IVec2::new(BACKGROUND_TILE, separator.height());
        tile_texture(
            atlas,
            GuiTextureId::HeaderSeparator,
            separator,
            separator.min,
            tile,
            out,
        );
    }
    let mut scrolls = false;
    for (index, tab) in bar.tabs().iter().enumerate() {
        let label_width = font.str_width(&tab.label);
        let Some(frame) = bar.tab_frame(widget.rect(), index, label_width, now_ms) else {
            continue;
        };
        let bounds = frame.bounds;
        if let Some(sprite) = menu.widgets.tab_sprite(widget, index) {
            draw_sprite(
                &atlas.sprite(tab_sprite_id(sprite)),
                IRect::new(bounds.x, bounds.y, bounds.right(), bounds.bottom()),
                out,
            );
        }
        let color = frame.label_color;
        if let Some(background) = frame.background {
            let background = IRect::new(
                background.x,
                background.y,
                background.right(),
                background.bottom(),
            );
            let tile = IVec2::splat(BACKGROUND_TILE);
            tile_texture(
                atlas,
                GuiTextureId::MenuBackground,
                background,
                background.min,
                tile,
                out,
            );
        }
        if let Some(line) = frame.line {
            out.push(GuiQuad::Fill {
                rect: IRect::new(line.x, line.y, line.right(), line.bottom()),
                color,
            });
        }
        let layout = frame.label;
        scrolls |= layout.scrolls;
        if let Some(clip) = layout.clip {
            out.push(GuiQuad::Clip {
                rect: IRect::new(clip.x, clip.y, clip.right(), clip.bottom()),
            });
        }
        draw_str(
            font,
            layout.origin.ivec2().as_vec2(),
            &tab.label,
            color,
            GlyphStyle::default(),
            Shadow::Drawn,
            out,
        );
        if layout.clip.is_some() {
            out.push(GuiQuad::EndClip);
        }
    }
    scrolls
}

fn tab_sprite_id(sprite: TabSprite) -> GuiSpriteId {
    match (sprite.current, sprite.highlighted) {
        (false, false) => GuiSpriteId::Tab,
        (false, true) => GuiSpriteId::TabHighlighted,
        (true, false) => GuiSpriteId::TabSelected,
        (true, true) => GuiSpriteId::TabSelectedHighlighted,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) mod jar {

        use mcrs_minecraft_client_widget::{GuiInput, Widgets};

        use mcrs_minecraft_gui_geometry::{GuiExtent, GuiPoint};
        use mcrs_minecraft_widget_kernel::{Tab, WidgetId};

        use super::*;
        use crate::menu_draw::draw_menu;
        use bevy::math::UVec2;
        use mcrs_minecraft_gui_fixtures::gui_test_assets::ATLAS;
        use mcrs_minecraft_gui_fixtures::gui_test_assets::corpus_font;
        use mcrs_minecraft_gui_scene::GuiSize;
        use mcrs_minecraft_gui_screen::WorldShown;

        const GUI: GuiSize = GuiSize {
            width: 427,
            height: 240,
            scale: 2,
            framebuffer: UVec2::new(854, 480),
        };

        pub(crate) fn each_tab_at_427_draws_the_sprite_of_its_state_in_its_rectangle() {
            let tab = |label: &str| Tab {
                label: label.into(),
                active: true,
            };
            let bar = TabBar::new(vec![tab("Game"), tab("World"), tab("More")]);
            let rect = bar.menu_rect(GUI.width);
            let cases = [
                (
                    GuiPoint::new(300, 10),
                    [
                        GuiSpriteId::TabSelected,
                        GuiSpriteId::Tab,
                        GuiSpriteId::TabHighlighted,
                    ],
                ),
                (
                    GuiPoint::new(50, 10),
                    [
                        GuiSpriteId::TabSelectedHighlighted,
                        GuiSpriteId::Tab,
                        GuiSpriteId::Tab,
                    ],
                ),
            ];
            for (mouse, sprites) in cases {
                let extent = GuiExtent::new(GUI.width, GUI.height);
                let away = GuiInput::new(GuiPoint::new(-100, -100));
                let mut widgets = Widgets::new(extent, away);
                let kind = WidgetKind::TabBar(bar.clone());
                let widget = Widget::new(WidgetId(1), rect, String::new(), kind);
                widgets.push(widget).unwrap();
                widgets.mouse_move(mouse);
                let menu = Menu::new(widgets);
                let mut quads = Vec::new();
                draw_menu(
                    &menu,
                    WorldShown::Hidden,
                    0,
                    GUI,
                    &ATLAS.layout,
                    corpus_font(),
                    &mut quads,
                );

                let mut from = 0;
                for (left, name) in [28, 152, 276].into_iter().zip(sprites) {
                    let mut run = Vec::new();
                    draw_sprite(
                        &ATLAS.layout.sprite(name),
                        IRect::new(left, 0, left + 124, 24),
                        &mut run,
                    );
                    let at = quads
                        .get(from..)
                        .and_then(|rest| rest.windows(run.len()).position(|w| w == run));
                    assert!(at.is_some(), "{mouse:?}: {name:?} at {left}");
                    from += at.unwrap() + run.len();
                }
            }
        }
    }
}
