use core::ops::Range;

use bevy::math::IRect;
use mcrs_minecraft_client_widget::Widget;
use mcrs_minecraft_edit_box::{EditBox, EditBoxFrame, EditBoxHighlight, EditBoxPart};
use mcrs_minecraft_gui_geometry::GuiPoint;

use mcrs_minecraft_font::{Font, GlyphStyle, Slant, Span};
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_atlas::GuiSpriteId;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_primitives::Shadow;
use mcrs_minecraft_gui_primitives::draw_sprite;
use mcrs_minecraft_gui_primitives::{draw_str, draw_text};
use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_gui_scene::QuadSink;

const UNDERSCORE: &str = "_";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditBoxRun {
    pub range: Range<usize>,
    pub color: u32,
    pub slant: Slant,
}

impl EditBoxRun {
    #[must_use]
    pub fn new(range: Range<usize>, color: u32) -> Self {
        Self {
            range,
            color,
            slant: Slant::Upright,
        }
    }

    #[must_use]
    pub fn italic(self) -> Self {
        Self {
            slant: Slant::Italic,
            ..self
        }
    }
}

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
    edit.draw(frame, &|text| font.str_width(text), &mut |part| {
        draw_edit_box_part(atlas, font, &[], part, out);
    });
}

pub fn draw_edit_box_part(
    atlas: &GuiAtlasLayout,
    font: &Font,
    runs: &[EditBoxRun],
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
            at,
            text,
            start,
            color,
        } => draw_runs(font, at, text, start, color, runs, out),
        EditBoxPart::Suggestion { at, text, color } => {
            draw_run(font, at, text, color, Slant::Upright, out);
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
        EditBoxPart::CaretUnderscore { at, color } => {
            draw_run(font, at, UNDERSCORE, color, Slant::Upright, out);
        }
        _ => {}
    }
}

fn draw_runs(
    font: &Font,
    at: GuiPoint,
    text: &str,
    start: usize,
    color: u32,
    runs: &[EditBoxRun],
    out: &mut impl QuadSink,
) {
    if runs.is_empty() {
        draw_run(font, at, text, color, Slant::Upright, out);
        return;
    }
    let end = start.saturating_add(text.len());
    for run in runs {
        let from = run.range.start.max(start).saturating_sub(start);
        let to = run.range.end.min(end).saturating_sub(start);
        let Some(part) = text.get(from..to).filter(|part| !part.is_empty()) else {
            continue;
        };
        let before = text.get(..from).unwrap_or_default();
        let x = at.x.saturating_add(font.str_width(before));
        draw_run(
            font,
            GuiPoint::new(x, at.y),
            part,
            run.color,
            run.slant,
            out,
        );
    }
}

fn draw_run(
    font: &Font,
    at: GuiPoint,
    text: &str,
    color: u32,
    slant: Slant,
    out: &mut impl QuadSink,
) {
    draw_str(
        font,
        at.ivec2().as_vec2(),
        text,
        color,
        GlyphStyle {
            slant,
            ..GlyphStyle::default()
        },
        Shadow::Drawn,
        out,
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use mcrs_minecraft_gui_fixtures::gui_test_assets::corpus_font;

    pub(crate) fn runs_split_the_visible_text_and_clip_to_it() {
        use Slant::{Italic, Upright};
        let font = corpus_font();
        let cases = [
            (
                "no runs",
                "hello",
                0,
                vec![],
                vec![(10, "hello", 7, Upright)],
            ),
            (
                "two runs",
                "hello world",
                0,
                vec![EditBoxRun::new(0..5, 1), EditBoxRun::new(5..11, 2)],
                vec![(10, "hello", 1, Upright), (34, " world", 2, Upright)],
            ),
            (
                "a gap draws nothing",
                "hello world",
                0,
                vec![EditBoxRun::new(6..11, 2)],
                vec![(38, "world", 2, Upright)],
            ),
            (
                "runs clip to the start of the view and keep their slant",
                "world",
                6,
                vec![EditBoxRun::new(0..8, 1).italic(), EditBoxRun::new(8..11, 2)],
                vec![(10, "wo", 1, Italic), (22, "rld", 2, Upright)],
            ),
            (
                "runs clip to the end of the view",
                "wor",
                6,
                vec![EditBoxRun::new(6..11, 1)],
                vec![(10, "wor", 1, Upright)],
            ),
        ];
        for (name, text, start, runs, expected) in cases {
            let mut drawn = Vec::new();
            draw_runs(
                font,
                GuiPoint::new(10, 20),
                text,
                start,
                7,
                &runs,
                &mut drawn,
            );
            let mut want = Vec::new();
            for (x, piece, color, slant) in expected {
                draw_run(font, GuiPoint::new(x, 20), piece, color, slant, &mut want);
            }
            assert_eq!(drawn, want, "{name}");
        }
    }
}
