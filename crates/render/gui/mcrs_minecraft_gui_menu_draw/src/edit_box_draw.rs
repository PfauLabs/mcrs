use bevy::math::IRect;
use mcrs_minecraft_client_widget::Widget;
use mcrs_minecraft_edit_box::{EditBox, EditBoxFrame, EditBoxHighlight, EditBoxPart};
use mcrs_minecraft_gui_geometry::GuiPoint;

use mcrs_minecraft_font::{Font, Span, Weight};
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_atlas::GuiSpriteId;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_primitives::Shadow;
use mcrs_minecraft_gui_primitives::draw_sprite;
use mcrs_minecraft_gui_primitives::{draw_str, draw_text};
use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_gui_scene::QuadSink;

const UNDERSCORE: &str = "_";

pub(crate) fn draw_edit_box(
    menu: &Menu,
    widget: &Widget,
    edit: &EditBox,
    now_ms: u64,
    atlas: &GuiAtlasLayout,
    font: &Font,
    out: &mut impl QuadSink,
) {
    let hint = menu
        .hints
        .iter()
        .find(|entry| entry.widget == widget.id())
        .map(|entry| entry.text.as_slice());
    let highlight = if menu.widgets.is_highlighted(widget) {
        EditBoxHighlight::On
    } else {
        EditBoxHighlight::Off
    };
    let frame = EditBoxFrame {
        hint,
        highlight,
        ..EditBoxFrame::new(widget.rect(), now_ms)
    };
    draw_edit_box_in(frame, edit, atlas, font, out);
}

pub(crate) fn draw_edit_box_in(
    frame: EditBoxFrame<'_, &[Span]>,
    edit: &EditBox,
    atlas: &GuiAtlasLayout,
    font: &Font,
    out: &mut impl QuadSink,
) {
    edit.draw(frame, &|text| font.str_width(text), &[], &mut |part| {
        draw_edit_box_part(atlas, font, part, out);
    });
}

pub fn draw_edit_box_part(
    atlas: &GuiAtlasLayout,
    font: &Font,
    part: EditBoxPart<'_, &[Span]>,
    out: &mut impl QuadSink,
) {
    match part {
        EditBoxPart::Frame { rect, highlighted } => {
            let id = if highlighted {
                GuiSpriteId::TextFieldHighlighted
            } else {
                GuiSpriteId::TextField
            };
            draw_sprite(
                &atlas.sprite(id),
                IRect::new(rect.x, rect.y, rect.right(), rect.bottom()),
                out,
            );
        }
        EditBoxPart::Text {
            at, text, color, ..
        }
        | EditBoxPart::Suggestion { at, text, color } => {
            draw_run(font, at, text, color, out);
        }
        EditBoxPart::Hint { at, hint } => draw_text(font, at.ivec2(), hint, Shadow::Drawn, out),
        EditBoxPart::Selection { rect, invert } => out.push(GuiQuad::Highlight {
            rect: IRect::new(rect.x, rect.y, rect.right(), rect.bottom()),
            invert,
        }),
        EditBoxPart::CaretBar { rect, color } => out.push(GuiQuad::Fill {
            rect: IRect::new(rect.x, rect.y, rect.right(), rect.bottom()),
            color,
        }),
        EditBoxPart::CaretUnderscore { at, color } => draw_run(font, at, UNDERSCORE, color, out),
        _ => {}
    }
}

fn draw_run(font: &Font, at: GuiPoint, text: &str, color: u32, out: &mut impl QuadSink) {
    draw_str(
        font,
        at.ivec2().as_vec2(),
        text,
        color,
        Weight::Regular,
        Shadow::Drawn,
        out,
    );
}
