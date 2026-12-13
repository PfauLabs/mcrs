use bevy::math::{IRect, IVec2, Vec2};
use mcrs_minecraft_client_widget::{ButtonSprite, Overflow, Widget, WidgetKind, WidgetSprite};
use mcrs_minecraft_gui_geometry::{CHECKBOX_SIZE, GuiRect, LINE_HEIGHT};
use mcrs_minecraft_widget_kernel::checkbox_label_origin;

use crate::edit_box_draw::draw_edit_box;
use crate::tab_bar_draw::draw_tab_bar;
use mcrs_minecraft_font::{Font, Weight};
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_atlas::GuiSpriteId;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_primitives::Shadow;
use mcrs_minecraft_gui_primitives::draw_outlined_box;
use mcrs_minecraft_gui_primitives::draw_sprite;
use mcrs_minecraft_gui_primitives::draw_str;
use mcrs_minecraft_gui_scene::QuadSink;
use mcrs_minecraft_gui_scene::{GuiQuad, WHITE};

const ELLIPSIS: &str = "...";

pub(crate) fn draw_leaf(
    menu: &Menu,
    widget: &Widget,
    now_ms: u64,
    atlas: &GuiAtlasLayout,
    font: &Font,
    out: &mut impl QuadSink,
) -> bool {
    match *widget.kind() {
        WidgetKind::TabBar(_) => draw_tab_bar(menu, widget, now_ms, atlas, font, out),
        WidgetKind::SectionLabel => {
            draw_section_label_box(menu, widget, out);
            draw_caption(widget, now_ms, font, out)
        }
        WidgetKind::EditBox(ref edit) => {
            draw_edit_box(menu, widget, edit, now_ms, atlas, font, out);
            false
        }
        _ => {
            draw_sprites(menu, widget, atlas, font, out);
            draw_caption(widget, now_ms, font, out)
        }
    }
}

fn draw_sprites(
    menu: &Menu,
    widget: &Widget,
    atlas: &GuiAtlasLayout,
    font: &Font,
    out: &mut impl QuadSink,
) {
    let rect = widget.rect();
    match menu.widgets.sprite(widget) {
        Some(WidgetSprite::Button(button)) => {
            let id = match button {
                ButtonSprite::Normal => GuiSpriteId::Button,
                ButtonSprite::Highlighted => GuiSpriteId::ButtonHighlighted,
                ButtonSprite::Disabled => GuiSpriteId::ButtonDisabled,
            };
            draw_sprite(
                &atlas.sprite(id),
                IRect::new(rect.x, rect.y, rect.right(), rect.bottom()),
                out,
            );
        }
        Some(WidgetSprite::Checkbox {
            selected,
            highlighted,
        }) => {
            let id = match (selected, highlighted) {
                (false, false) => GuiSpriteId::Checkbox,
                (false, true) => GuiSpriteId::CheckboxHighlighted,
                (true, false) => GuiSpriteId::CheckboxSelected,
                (true, true) => GuiSpriteId::CheckboxSelectedHighlighted,
            };
            let square = GuiRect::new(rect.x, rect.y, CHECKBOX_SIZE, CHECKBOX_SIZE);
            draw_sprite(
                &atlas.sprite(id),
                IRect::new(square.x, square.y, square.right(), square.bottom()),
                out,
            );
        }
        Some(WidgetSprite::Slider {
            bar_highlighted,
            handle_highlighted,
            handle_rect,
        }) => {
            let bar = if bar_highlighted {
                GuiSpriteId::SliderHighlighted
            } else {
                GuiSpriteId::Slider
            };
            let handle = if handle_highlighted {
                GuiSpriteId::SliderHandleHighlighted
            } else {
                GuiSpriteId::SliderHandle
            };
            draw_sprite(
                &atlas.sprite(bar),
                IRect::new(rect.x, rect.y, rect.right(), rect.bottom()),
                out,
            );
            draw_sprite(
                &atlas.sprite(handle),
                IRect::new(
                    handle_rect.x,
                    handle_rect.y,
                    handle_rect.right(),
                    handle_rect.bottom(),
                ),
                out,
            );
        }
        Some(WidgetSprite::Image {
            active,
            highlighted,
        }) => {
            let Some(image) = menu.images.iter().find(|image| image.widget == widget.id()) else {
                return;
            };
            let id = match (active, highlighted) {
                (true, false) => image.active,
                (true, true) => image.active_highlighted,
                (false, false) => image.inactive,
                (false, true) => image.inactive_highlighted,
            };
            draw_sprite(
                &atlas.sprite(id),
                IRect::new(rect.x, rect.y, rect.right(), rect.bottom()),
                out,
            );
        }
        _ => {}
    }
    if let WidgetKind::IconButton { icon, .. } = *widget.kind()
        && let Some(origin) = widget.icon_origin(font.str_width(&widget.caption))
        && let Some(entry) = menu.icons.iter().find(|entry| entry.widget == widget.id())
    {
        let bounds = GuiRect::new(origin.x, origin.y, icon.width, icon.height);
        draw_sprite(
            &atlas.sprite(entry.sprite),
            IRect::new(bounds.x, bounds.y, bounds.right(), bounds.bottom()),
            out,
        );
    }
}

fn draw_caption(widget: &Widget, now_ms: u64, font: &Font, out: &mut impl QuadSink) -> bool {
    let caption = widget.caption.as_str();
    let color = widget.caption_color();
    match *widget.kind() {
        WidgetKind::Checkbox { .. } => {
            let count = i32::try_from(caption.lines().count()).unwrap_or(i32::MAX);
            let origin = checkbox_label_origin(widget.rect(), count).ivec2();
            for (line, text) in (0..).zip(caption.lines()) {
                let at = origin + IVec2::new(0, LINE_HEIGHT * line);
                draw_str(
                    font,
                    at.as_vec2(),
                    text,
                    color,
                    Weight::Regular,
                    Shadow::Drawn,
                    out,
                );
            }
            false
        }
        WidgetKind::MultiLineText { .. } => {
            for (line, text) in (0..).zip(caption.lines()) {
                if let Some(origin) = widget.line_origin(line, font.str_width(text)) {
                    draw_str(
                        font,
                        origin.ivec2().as_vec2(),
                        text,
                        color,
                        Weight::Regular,
                        Shadow::Drawn,
                        out,
                    );
                }
            }
            false
        }
        _ => {
            let width = font.str_width(caption);
            let Some(layout) = widget.caption_layout(width, now_ms) else {
                return false;
            };
            if let Some(clip) = layout.clip {
                out.push(GuiQuad::Clip {
                    rect: IRect::new(clip.x, clip.y, clip.right(), clip.bottom()),
                });
            }
            let origin = layout.origin.ivec2();
            match cut_room(widget, width, font) {
                Some(room) => {
                    let start = caption.get(..cut_end(font, caption, room)).unwrap_or("");
                    let x = draw_str(
                        font,
                        origin.as_vec2(),
                        start,
                        color,
                        Weight::Regular,
                        Shadow::Drawn,
                        out,
                    );
                    draw_str(
                        font,
                        Vec2::new(x, origin.y as f32),
                        ELLIPSIS,
                        color,
                        Weight::Regular,
                        Shadow::Drawn,
                        out,
                    );
                }
                None => {
                    draw_str(
                        font,
                        origin.as_vec2(),
                        caption,
                        color,
                        Weight::Regular,
                        Shadow::Drawn,
                        out,
                    );
                }
            }
            if layout.clip.is_some() {
                out.push(GuiQuad::EndClip);
            }
            layout.scrolls
        }
    }
}

fn cut_room(widget: &Widget, text_width: i32, font: &Font) -> Option<i32> {
    let WidgetKind::Text {
        max_width,
        overflow: Overflow::Cut,
    } = *widget.kind()
    else {
        return None;
    };
    let limit = max_width.unwrap_or(widget.rect().width);
    (text_width > limit).then(|| limit - font.str_width(ELLIPSIS))
}

fn cut_end(font: &Font, text: &str, room: i32) -> usize {
    let mut width = 0.0;
    for (index, ch) in text.char_indices() {
        width += font.advance(ch, Weight::Regular);
        if width > room as f32 {
            return index;
        }
    }
    text.len()
}

pub(crate) fn draw_section_label_box(menu: &Menu, widget: &Widget, out: &mut impl QuadSink) {
    if menu.widgets.focused() != Some(widget.id()) {
        return;
    }
    let rect = widget.rect();
    draw_outlined_box(
        IRect::new(rect.x, rect.y, rect.right(), rect.bottom()),
        WHITE,
        out,
    );
}
