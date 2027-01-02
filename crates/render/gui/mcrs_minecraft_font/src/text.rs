use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_text::Color;
use mcrs_minecraft_text::RgbColor;
use mcrs_minecraft_text_flatten::{GlyphFont, Projection, UnitBudget, flatten};

use crate::font::{Font, Span};
use crate::font_glyph::{GlyphStyle, Slant, Weight};
use crate::language::ClientLanguage;
use crate::span_events::{Interner, SpanEvents};

pub fn argb(color: Color) -> u32 {
    let rgb = match color {
        Color::Rgb(rgb) => rgb,
        Color::Named(named) => RgbColor::from(named),
    };
    0xFF00_0000 | u32::from(rgb.r) << 16 | u32::from(rgb.g) << 8 | u32::from(rgb.b)
}

pub fn text_spans(text: &Text<Named>, language: &ClientLanguage, color: u32) -> Vec<Span> {
    spans(text, language, color, None)
}

pub fn text_spans_with_events(
    text: &Text<Named>,
    language: &ClientLanguage,
    color: u32,
    events: &mut SpanEvents,
) -> Vec<Span> {
    spans(text, language, color, Some(events))
}

fn spans(
    text: &Text<Named>,
    language: &ClientLanguage,
    color: u32,
    events: Option<&mut SpanEvents>,
) -> Vec<Span> {
    let mut interner = events.map(Interner::new);
    let mut out = Vec::new();
    let mut budget = UnitBudget::new();
    flatten(language, text, Projection::Drawn, |run, style| {
        if matches!(style.font, Some(GlyphFont::Object(_))) {
            return;
        }
        let run = budget.take(run);
        if run.is_empty() {
            return;
        }
        let (hover, click) = match interner.as_mut() {
            Some(interner) => (
                style.hover_event.and_then(|hover| interner.hover(hover)),
                style.click_event.and_then(|click| interner.click(click)),
            ),
            None => (None, None),
        };
        out.push(Span {
            text: run.to_owned(),
            color: style.color.map_or(color, argb),
            style: GlyphStyle {
                weight: if style.bold {
                    Weight::Bold
                } else {
                    Weight::Regular
                },
                slant: if style.italic {
                    Slant::Italic
                } else {
                    Slant::Upright
                },
            },
            hover,
            click,
            insertion: style.insertion.map(Box::from),
        });
    });
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    ChatLog,
    Tooltip,
}

pub fn wrap(spans: &[Span], width: i32, style: Wrap, font: &Font, rows: &mut Vec<Vec<Span>>) {
    let tooltip = style == Wrap::Tooltip;
    if tooltip && spans.iter().all(|span| span.text.is_empty()) {
        return;
    }
    let mut row: Vec<Span> = Vec::new();
    let mut used = 0.0;
    let width = width as f32;
    let start_row = |row: &mut Vec<Span>, used: &mut f32, rows: &mut Vec<Vec<Span>>| {
        rows.push(std::mem::take(row));
        *used = 0.0;
        if !tooltip {
            row.push(Span::new(" ", 0xFFFF_FFFF));
            *used = font.advance(' ', Weight::Regular);
        }
    };
    for span in spans {
        for c in span.text.chars() {
            if c == '\n' {
                start_row(&mut row, &mut used, rows);
                continue;
            }
            let advance = font.advance(c, span.style.weight);
            if used + advance > width && used > 0.0 {
                if tooltip && c == ' ' {
                    start_row(&mut row, &mut used, rows);
                    continue;
                }
                let carried = take_last_word(&mut row);
                if tooltip {
                    trim_space(&mut row);
                }
                start_row(&mut row, &mut used, rows);
                for carried in carried {
                    used += font.exact_width(std::slice::from_ref(&carried));
                    row.push(carried);
                }
            }
            match row.last_mut() {
                Some(last)
                    if last.color == span.color
                        && last.style == span.style
                        && last.hover == span.hover
                        && last.click == span.click
                        && last.insertion == span.insertion =>
                {
                    last.text.push(c);
                }
                _ => row.push(Span {
                    text: c.to_string(),
                    ..span.clone()
                }),
            }
            used += advance;
        }
    }
    rows.push(row);
}

fn trim_space(row: &mut Vec<Span>) {
    if let Some(last) = row.last_mut()
        && last.text.ends_with(' ')
    {
        last.text.pop();
        if last.text.is_empty() {
            row.pop();
        }
    }
}

fn take_last_word(row: &mut Vec<Span>) -> Vec<Span> {
    let mut carried = Vec::new();
    while let Some(span) = row.pop() {
        let Some((head, tail)) = span.text.rsplit_once(' ') else {
            carried.push(span);
            continue;
        };
        if row.is_empty() && head.is_empty() {
            carried.push(span);
            break;
        }
        if tail.is_empty() {
            row.push(span);
        } else {
            carried.push(Span {
                text: tail.to_owned(),
                ..span.clone()
            });
            row.push(Span {
                text: format!("{head} "),
                ..span
            });
        }
        carried.reverse();
        return carried;
    }
    carried.reverse();
    *row = carried;
    Vec::new()
}

#[must_use]
pub fn row_texts(rows: &[Vec<Span>]) -> Vec<String> {
    rows.iter()
        .map(|row| row.iter().map(|span| span.text.as_str()).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_text::{ClickEvent, HoverEvent, Style, TranslateArg};
    use mcrs_minecraft_text_flatten::MAX_UNITS;

    #[test]
    fn drawn_spans_stop_at_the_unit_bound() {
        let language = ClientLanguage::from_json(br#"{"grow":"%1$s%1$s%1$s%1$s"}"#);
        let mut text = Text::plain("a".repeat(30_000));
        for _ in 0..3 {
            text = Text::translate_args("grow", vec![TranslateArg::Text(text)]);
        }
        let spans = text_spans(&text, &language, 0xFFFF_FFFF);
        let units: usize = spans
            .iter()
            .map(|span| span.text.encode_utf16().count())
            .sum();
        assert_eq!(units, MAX_UNITS);
    }

    #[test]
    fn many_runs_under_one_event_store_its_payload_once() {
        let text =
            Text::plain("§lX".repeat(1000)).styled(Style::new().hover(HoverEvent::ShowText {
                value: "tip".into(),
            }));
        let mut events = SpanEvents::default();
        let spans =
            text_spans_with_events(&text, &ClientLanguage::default(), 0xFFFF_FFFF, &mut events);
        assert_eq!(spans.len(), 1000);
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn click_event_and_insertion_pass_to_children_and_survive_wrapping() {
        let mut text = Text::plain("ab").styled(
            Style::new()
                .click(ClickEvent::SuggestCommand {
                    command: "/help".into(),
                })
                .insertion("ins"),
        );
        text.extra
            .push(Text::plain("cd").styled(Style::new().insertion("own")));
        let mut events = SpanEvents::default();
        let spans =
            text_spans_with_events(&text, &ClientLanguage::default(), 0xFFFF_FFFF, &mut events);
        assert_eq!(spans.len(), 2);
        assert!(
            spans
                .iter()
                .all(|span| span.click.and_then(|index| events.click(index)).is_some())
        );
        assert_eq!(spans[0].insertion.as_deref(), Some("ins"));
        assert_eq!(spans[1].insertion.as_deref(), Some("own"));
        let mut rows = Vec::new();
        wrap(&spans, 1000, Wrap::ChatLog, &Font::default(), &mut rows);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].len(), 2);
    }

    #[test]
    fn italic_style_propagates_from_text_and_prevents_span_merging() {
        let mut text = Text::plain("a").styled(Style::new().italic());
        text.extra.push(Text::plain("b"));
        let mut upright = Text::plain("c");
        upright.style.italic = Some(false);
        text.extra.push(upright);
        let spans = text_spans(&text, &ClientLanguage::default(), 0xFFFF_FFFF);
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].style.slant, Slant::Italic);
        assert_eq!(spans[1].style.slant, Slant::Italic);
        assert_eq!(spans[2].style.slant, Slant::Upright);

        let mut rows = Vec::new();
        wrap(
            &[spans[0].clone(), spans[2].clone()],
            1000,
            Wrap::Tooltip,
            &Font::default(),
            &mut rows,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].len(), 2);
        assert_eq!(rows[0][0].style.slant, Slant::Italic);
        assert_eq!(rows[0][1].style.slant, Slant::Upright);
    }
}
