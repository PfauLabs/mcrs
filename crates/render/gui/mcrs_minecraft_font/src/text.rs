use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_text::{Color, ObjectInfo, RgbColor};
use mcrs_minecraft_text_flatten::{GlyphFont, Projection, UnitBudget, flatten};

use crate::font::{Font, Span};
use crate::font_glyph::{AtlasObject, GlyphStyle, Slant, Weight};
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
        let object = match style.font {
            Some(GlyphFont::Object(ObjectInfo::Player { .. })) => return,
            Some(GlyphFont::Object(ObjectInfo::Atlas { atlas, sprite, .. })) => Some(AtlasObject {
                atlas: atlas.clone(),
                sprite: sprite.clone(),
            }),
            Some(GlyphFont::Named(_)) | None => None,
        };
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
        let foreground = style
            .color
            .map_or(color, |c| (color & 0xFF00_0000) | (argb(c) & 0x00FF_FFFF));
        out.push(Span {
            text: run.to_owned(),
            color: foreground,
            shadow_color: style.shadow_color.map(|shadow| shadow.0 as u32),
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
            object,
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
            let advance = font.span_advance(span, c);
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
                        && last.shadow_color == span.shadow_color
                        && last.style == span.style
                        && last.object.is_none()
                        && span.object.is_none()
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
    let Some((index, kept, tail)) = row
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, span)| {
            let (head, tail) = span.text.rsplit_once(' ')?;
            Some((index, head.len() + 1, tail.to_owned()))
        })
        .filter(|&(index, kept, _)| index > 0 || kept > 1)
    else {
        return Vec::new();
    };
    let tail = row.get_mut(index).filter(|_| !tail.is_empty()).map(|span| {
        span.text.truncate(kept);
        Span {
            text: tail,
            ..span.clone()
        }
    });
    tail.into_iter().chain(row.drain(index + 1..)).collect()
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
    use mcrs_minecraft_text::{IntoText, TranslateArg};
    use mcrs_minecraft_text_flatten::MAX_UNITS;

    #[test]
    fn drawn_spans_stop_at_the_unit_bound() {
        let language = ClientLanguage::from_json(br#"{"grow":"%1$s%1$s%1$s%1$s"}"#);
        let mut text = Text::text("a".repeat(30_000));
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
        let text = Text::text("§lX".repeat(1000)).on_hover_show_text("tip");
        let mut events = SpanEvents::default();
        let spans =
            text_spans_with_events(&text, &ClientLanguage::default(), 0xFFFF_FFFF, &mut events);
        assert_eq!(spans.len(), 1000);
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn click_event_and_insertion_pass_to_children_and_survive_wrapping() {
        let text = Text::text("ab")
            .on_click_suggest_command("/help")
            .insertion("ins");
        let mut text = text;
        text.extra.push(Text::text("cd").insertion("own"));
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
        let mut text = Text::text("a").italic();
        text.extra.push(Text::text("b"));
        text.extra.push(Text::text("c").not_italic());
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

    fn atlas_test_spans() -> Vec<Span> {
        let text: Text<Named> = serde_json::from_str(
            r#"{"text":"","extra":[
                {"sprite":"minecraft:block/stone","color":"red","font":"minecraft:illageralt","fallback":"FB","shadow_color":305419896},
                {"atlas":"minecraft:items","sprite":"minecraft:item/diamond","bold":true},
                {"atlas":"minecraft:blocks","sprite":"minecraft:block/dirt","italic":true},
                {"atlas":"minecraft:blocks","sprite":"minecraft:block/dirt","obfuscated":true},
                {"atlas":"minecraft:no_such_atlas","sprite":"minecraft:block/stone"},
                {"atlas":"minecraft:no_such_atlas","sprite":"minecraft:block/stone","bold":true},
                {"atlas":"my:blocks","sprite":"minecraft:block/stone"},
                {"player":{"name":"Alex"}}
            ]}"#,
        )
        .unwrap();
        text_spans(&text, &ClientLanguage::default(), 0x8012_3456)
    }

    #[test]
    fn atlas_objects_preserve_metadata_and_measure_width() {
        use mcrs_minecraft_resource::ResourceLocationBuf;

        let obj_span = |atlas: &str, sprite: &str, color, shadow_color, style| Span {
            text: "\u{fffc}".to_owned(),
            color,
            shadow_color,
            style,
            object: Some(AtlasObject {
                atlas: ResourceLocationBuf::read(atlas).unwrap(),
                sprite: ResourceLocationBuf::read(sprite).unwrap(),
            }),
            hover: None,
            click: None,
            insertion: None,
        };
        let font = Font::default();
        let spans = atlas_test_spans();
        let bold = GlyphStyle {
            weight: Weight::Bold,
            slant: Slant::Upright,
        };
        let italic = GlyphStyle {
            weight: Weight::Regular,
            slant: Slant::Italic,
        };
        assert_eq!(
            spans,
            [
                obj_span(
                    "minecraft:blocks",
                    "minecraft:block/stone",
                    0x80FF_5555,
                    Some(0x1234_5678),
                    GlyphStyle::default(),
                ),
                obj_span(
                    "minecraft:items",
                    "minecraft:item/diamond",
                    0x8012_3456,
                    None,
                    bold,
                ),
                obj_span(
                    "minecraft:blocks",
                    "minecraft:block/dirt",
                    0x8012_3456,
                    None,
                    italic,
                ),
                obj_span(
                    "minecraft:blocks",
                    "minecraft:block/dirt",
                    0x8012_3456,
                    None,
                    GlyphStyle::default(),
                ),
                obj_span(
                    "minecraft:no_such_atlas",
                    "minecraft:block/stone",
                    0x8012_3456,
                    None,
                    GlyphStyle::default(),
                ),
                obj_span(
                    "minecraft:no_such_atlas",
                    "minecraft:block/stone",
                    0x8012_3456,
                    None,
                    bold,
                ),
                obj_span(
                    "my:blocks",
                    "minecraft:block/stone",
                    0x8012_3456,
                    None,
                    GlyphStyle::default(),
                ),
            ]
        );
        let widths: Vec<_> = spans
            .iter()
            .map(|span| {
                let single = std::slice::from_ref(span);
                (font.exact_width(single), font.width(single))
            })
            .collect();
        assert_eq!(
            widths,
            [
                (8.0, 8),
                (9.0, 9),
                (8.0, 8),
                (8.0, 8),
                (6.0, 6),
                (7.0, 7),
                (6.0, 6),
            ]
        );
    }

    #[test]
    fn atlas_objects_hit_test_and_wrap_without_merging() {
        use crate::font::span_at;
        use bevy_math::IVec2;

        let font = Font::default();
        let spans = atlas_test_spans();
        let hit = |x| {
            span_at(&font, IVec2::ZERO, &spans, IVec2::new(x, 0))
                .and_then(|span| span.object.as_ref())
                .map(|object| object.sprite.as_str())
        };
        let hits = [-1, 0, 7, 8, 16, 17, 24, 25, 32, 33, 38, 39, 45, 46, 51, 52].map(hit);
        assert_eq!(
            hits,
            [
                None,
                Some("minecraft:block/stone"),
                Some("minecraft:block/stone"),
                Some("minecraft:item/diamond"),
                Some("minecraft:item/diamond"),
                Some("minecraft:block/dirt"),
                Some("minecraft:block/dirt"),
                Some("minecraft:block/dirt"),
                Some("minecraft:block/dirt"),
                Some("minecraft:block/stone"),
                Some("minecraft:block/stone"),
                Some("minecraft:block/stone"),
                Some("minecraft:block/stone"),
                Some("minecraft:block/stone"),
                Some("minecraft:block/stone"),
                None,
            ]
        );

        let stone = &spans[0];
        let no_merge_shadow = Span {
            shadow_color: Some(0xFFFF_0000),
            ..Span::new("a", 0xFFFF_FFFF)
        };
        let mut rows = Vec::new();
        wrap(
            &[
                stone.clone(),
                stone.clone(),
                Span::new("a", 0xFFFF_FFFF),
                no_merge_shadow,
            ],
            100,
            Wrap::Tooltip,
            &font,
            &mut rows,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].len(), 4);

        rows.clear();
        wrap(
            &[stone.clone(), spans[1].clone()],
            16,
            Wrap::Tooltip,
            &font,
            &mut rows,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], std::slice::from_ref(stone));
        assert_eq!(rows[1], std::slice::from_ref(&spans[1]));

        rows.clear();
        wrap(
            &[stone.clone(), spans[1].clone()],
            16,
            Wrap::ChatLog,
            &font,
            &mut rows,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], std::slice::from_ref(stone));
        assert_eq!(rows[1], [Span::new(" ", 0xFFFF_FFFF), spans[1].clone()]);

        rows.clear();
        wrap(
            &[
                Span::new("a ", 0xFFFF_FFFF),
                stone.clone(),
                Span::new("b", 0xFFFF_FFFF),
            ],
            25,
            Wrap::Tooltip,
            &font,
            &mut rows,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], [Span::new("a", 0xFFFF_FFFF)]);
        assert_eq!(rows[1], [stone.clone(), Span::new("b", 0xFFFF_FFFF)]);
    }
}
