use core::mem;

use bevy::ecs::component::Component;
use bevy::math::{IRect, IVec2};
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_widget_kernel::{TooltipRequest, WidgetId};

use crate::sprite_draw::draw_sprite;
use mcrs_minecraft_font::{Font, Span};

use crate::text_draw::{self, Shadow};
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_atlas::GuiSpriteId;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::QuadSink;

const LINE: i32 = 10;
const OFFSET: i32 = 12;
const FIRST_LINE_GAP: i32 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineGap {
    #[default]
    Uniform,
    After(usize),
}

#[derive(Component, Debug, Default)]
pub struct Tooltip {
    lines: Vec<Vec<Span>>,
    at: IVec2,
    widget: Option<TooltipRequest>,
    gap: LineGap,
    requested: bool,
}

impl Tooltip {
    pub fn clear(&mut self) {
        self.requested = false;
    }

    pub fn request(&mut self, at: IVec2, lines: impl FnOnce(&mut Vec<Vec<Span>>)) {
        if self.requested {
            return;
        }
        self.lines.clear();
        lines(&mut self.lines);
        if self.lines.is_empty() {
            return;
        }
        self.requested = true;
        self.at = at;
        self.widget = None;
        self.gap = LineGap::Uniform;
    }

    pub fn request_lines(&mut self, at: IVec2, lines: &[Vec<Span>]) {
        if self.requested || lines.is_empty() {
            return;
        }
        if self.lines != lines {
            self.lines.clear();
            self.lines.extend_from_slice(lines);
        }
        self.requested = true;
        self.at = at;
        self.widget = None;
        self.gap = LineGap::Uniform;
    }

    pub fn request_widget(
        &mut self,
        widget: TooltipRequest,
        focused: Option<WidgetId>,
        gap: LineGap,
        lines: impl FnOnce(&mut Vec<Vec<Span>>),
    ) {
        let replaces = focused == Some(widget.widget);
        if self.requested && !replaces {
            return;
        }
        let shown = mem::take(&mut self.lines);
        lines(&mut self.lines);
        if self.lines.is_empty() {
            self.lines = shown;
            return;
        }
        self.requested = true;
        self.widget = Some(widget);
        self.gap = gap;
    }

    pub fn request_widget_lines(
        &mut self,
        widget: TooltipRequest,
        focused: Option<WidgetId>,
        gap: LineGap,
        lines: &[Vec<Span>],
    ) {
        if lines.is_empty() || (self.requested && focused != Some(widget.widget)) {
            return;
        }
        if self.lines != lines {
            self.lines.clear();
            self.lines.extend_from_slice(lines);
        }
        self.requested = true;
        self.widget = Some(widget);
        self.gap = gap;
    }

    pub fn lines(&self) -> Option<&[Vec<Span>]> {
        self.requested.then_some(self.lines.as_slice())
    }

    pub fn draw(&self, gui: GuiSize, atlas: &GuiAtlasLayout, font: &Font, out: &mut impl QuadSink) {
        let Some(lines) = self.lines() else {
            return;
        };
        let size = content_size(font, lines, self.gap);
        let at = match self.widget {
            Some(widget) => {
                let origin = widget.origin(GuiExtent::new(size.x, size.y));
                IVec2::new(origin.x, origin.y)
            }
            None => content_origin(self.at, size, IVec2::new(gui.width, gui.height)),
        };
        let background = IRect::from_corners(at - OFFSET, at + size + OFFSET);
        for sprite in [GuiSpriteId::TooltipBackground, GuiSpriteId::TooltipFrame] {
            draw_sprite(&atlas.sprite(sprite), background, out);
        }
        for (index, line) in lines.iter().enumerate() {
            text_draw::draw_text(
                font,
                IVec2::new(at.x, at.y + line_top(index, self.gap)),
                line,
                Shadow::Drawn,
                out,
            );
        }
    }
}

fn content_size(font: &Font, lines: &[Vec<Span>], gap: LineGap) -> IVec2 {
    let width = lines.iter().map(|line| font.width(line)).max().unwrap_or(0);
    let rows = LINE * lines.len() as i32;
    let height = match gap {
        LineGap::After(count) if count > 0 && count < lines.len() => rows,
        LineGap::After(_) | LineGap::Uniform => rows - 2,
    };
    IVec2::new(width, height)
}

fn line_top(index: usize, gap: LineGap) -> i32 {
    let shift = match gap {
        LineGap::After(count) if count > 0 && index >= count => FIRST_LINE_GAP,
        LineGap::After(_) | LineGap::Uniform => 0,
    };
    LINE * index as i32 + shift
}

fn content_origin(mouse: IVec2, size: IVec2, gui: IVec2) -> IVec2 {
    let mut at = mouse + IVec2::new(OFFSET, -OFFSET);
    if at.x + size.x > gui.x {
        at.x = (at.x - 2 * OFFSET - size.x).max(4);
    }
    if at.y + size.y + 3 > gui.y {
        at.y = gui.y - size.y - 3;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_height_of_each_gap() {
        let font = Font::default();
        let rows = |count: usize| vec![Vec::new(); count];
        let heights = [
            (LineGap::Uniform, 1, 8),
            (LineGap::Uniform, 2, 18),
            (LineGap::After(1), 1, 8),
            (LineGap::After(1), 2, 20),
        ];
        for (gap, count, height) in heights {
            assert_eq!(content_size(&font, &rows(count), gap).y, height);
        }
    }

    #[test]
    fn the_first_request_with_lines_wins_until_the_frame_clears() {
        use mcrs_minecraft_gui_scene::WHITE;
        fn line(text: &'static str) -> impl FnOnce(&mut Vec<Vec<Span>>) {
            move |rows| rows.push(vec![Span::new(text, WHITE)])
        }
        let shown = |tooltip: &Tooltip| tooltip.lines().map(|lines| lines[0][0].text.clone());
        let mut tooltip = Tooltip::default();
        tooltip.request(IVec2::new(1, 1), |_| {});
        tooltip.request(IVec2::new(2, 2), line("tag"));
        tooltip.request(IVec2::new(3, 3), line("suggestion"));
        tooltip.request(IVec2::new(4, 4), line("hover"));
        assert_eq!(
            (shown(&tooltip).as_deref(), tooltip.at),
            (Some("tag"), IVec2::new(2, 2))
        );
        tooltip.clear();
        assert!(tooltip.lines().is_none());
        tooltip.request(IVec2::new(5, 5), line("hover"));
        assert_eq!(shown(&tooltip).as_deref(), Some("hover"));
    }

    #[test]
    fn only_the_request_of_the_focused_widget_replaces_the_first_request() {
        use mcrs_minecraft_gui_geometry::GuiRect;
        use mcrs_minecraft_gui_scene::WHITE;
        use mcrs_minecraft_widget_kernel::TooltipAnchor;
        fn line(text: &'static str) -> impl FnOnce(&mut Vec<Vec<Span>>) {
            move |rows| rows.push(vec![Span::new(text, WHITE)])
        }
        let request = |id| TooltipRequest {
            widget: WidgetId(id),
            bounds: GuiRect::new(0, 0, 20, 20),
            screen: GuiExtent::new(100, 100),
            anchor: TooltipAnchor::Focus,
        };
        let shown = |tooltip: &Tooltip| {
            tooltip
                .lines()
                .map(|lines| (lines.len(), lines[0][0].text.clone()))
        };
        let focused = Some(WidgetId(2));
        let mut tooltip = Tooltip::default();
        tooltip.request(IVec2::new(1, 1), line("hover"));
        tooltip.request_widget(
            request(1),
            focused,
            LineGap::Uniform,
            line("hovered widget"),
        );
        tooltip.request_widget(request(2), focused, LineGap::Uniform, |_| {});
        assert_eq!(shown(&tooltip), Some((1, "hover".into())));
        assert_eq!(tooltip.widget, None);
        tooltip.request_widget(
            request(2),
            focused,
            LineGap::Uniform,
            line("focused widget"),
        );
        assert_eq!(shown(&tooltip), Some((1, "focused widget".into())));
        assert_eq!(tooltip.widget, Some(request(2)));
    }

    #[test]
    fn a_focused_widget_that_rewrites_the_lines_shows_only_its_own() {
        use mcrs_minecraft_gui_geometry::GuiRect;
        use mcrs_minecraft_gui_scene::WHITE;
        use mcrs_minecraft_widget_kernel::TooltipAnchor;
        let span = |text: &str| vec![Span::new(text, WHITE)];
        let focused = TooltipRequest {
            widget: WidgetId(2),
            bounds: GuiRect::new(0, 0, 20, 20),
            screen: GuiExtent::new(100, 100),
            anchor: TooltipAnchor::Focus,
        };
        let mut tooltip = Tooltip::default();
        tooltip.request_lines(IVec2::new(1, 1), &[span("first"), span("second")]);
        tooltip.request_widget(focused, Some(WidgetId(2)), LineGap::After(1), |rows| {
            rows.clear();
            rows.push(span("focused"));
        });
        assert_eq!(tooltip.lines(), Some([span("focused")].as_slice()));
        assert_eq!(
            (tooltip.widget, tooltip.gap),
            (Some(focused), LineGap::After(1))
        );
    }

    #[test]
    fn the_box_flips_left_at_the_right_edge_and_rises_at_the_bottom() {
        let gui = IVec2::new(427, 240);
        for (mouse, size, origin) in [
            ((100, 100), (50, 8), (112, 88)),
            ((400, 100), (50, 8), (338, 88)),
            ((10, 100), (420, 8), (4, 88)),
            ((100, 235), (50, 28), (112, 209)),
            ((100, 5), (50, 8), (112, -7)),
        ] {
            assert_eq!(
                content_origin(IVec2::from(mouse), IVec2::from(size), gui),
                IVec2::from(origin),
                "mouse {mouse:?}, size {size:?}"
            );
        }
    }
}
