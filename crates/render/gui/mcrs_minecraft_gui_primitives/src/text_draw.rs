use bevy::math::{IVec2, Vec2};

use mcrs_minecraft_font::{Font, GlyphStyle, Span, Weight, styled};
use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_gui_scene::QuadSink;

pub fn shadow_color(color: u32) -> u32 {
    (color & 0xFF00_0000) | ((color & 0x00FC_FCFC) >> 2)
}

pub fn draw_text(
    font: &Font,
    origin: IVec2,
    spans: &[Span],
    shadow: Shadow,
    out: &mut impl QuadSink,
) {
    draw_spans(font, origin, spans, |color| color, shadow, 1.0, out);
}

pub fn draw_tinted_text(
    font: &Font,
    origin: IVec2,
    spans: &[Span],
    tint: impl Fn(u32) -> u32,
    out: &mut impl QuadSink,
) {
    draw_spans(font, origin, spans, tint, Shadow::Drawn, 1.0, out);
}

pub fn draw_scaled_text(
    font: &Font,
    origin: IVec2,
    spans: &[Span],
    scale: f32,
    tint: impl Fn(u32) -> u32,
    out: &mut impl QuadSink,
) {
    draw_spans(font, origin, spans, tint, Shadow::Drawn, scale, out);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shadow {
    Drawn,
    Omitted,
}

fn draw_spans(
    font: &Font,
    origin: IVec2,
    spans: &[Span],
    tint: impl Fn(u32) -> u32,
    shadow: Shadow,
    scale: f32,
    out: &mut impl QuadSink,
) {
    let mut x = origin.x as f32;
    for span in spans {
        x = draw_scaled_glyphs(
            font,
            Vec2::new(x, origin.y as f32),
            span.text.chars().map(|ch| (ch, span.style)),
            tint(span.color),
            shadow,
            scale,
            out,
        );
    }
}

pub fn draw_str(
    font: &Font,
    origin: Vec2,
    text: &str,
    color: u32,
    style: GlyphStyle,
    shadow: Shadow,
    out: &mut impl QuadSink,
) -> f32 {
    draw_glyphs(font, origin, styled(text, style), color, shadow, out)
}

pub fn draw_glyphs(
    font: &Font,
    origin: Vec2,
    glyphs: impl Iterator<Item = (char, GlyphStyle)>,
    color: u32,
    shadow: Shadow,
    out: &mut impl QuadSink,
) -> f32 {
    draw_scaled_glyphs(font, origin, glyphs, color, shadow, 1.0, out)
}

fn draw_scaled_glyphs(
    font: &Font,
    origin: Vec2,
    glyphs: impl Iterator<Item = (char, GlyphStyle)>,
    color: u32,
    shadow: Shadow,
    scale: f32,
    out: &mut impl QuadSink,
) -> f32 {
    let mut x = origin.x;
    for (ch, style) in glyphs {
        let strikes = match style.weight {
            Weight::Bold => 2,
            Weight::Regular => 1,
        };
        let glyph = font.glyph(ch);
        if let Some(image) = glyph.image {
            let under = (shadow == Shadow::Drawn).then(|| (glyph.offset, shadow_color(color)));
            for (shift, color) in under.into_iter().chain([(0.0, color)]) {
                for strike in 0..strikes {
                    out.push(GuiQuad::Glyph {
                        pen: Vec2::new(
                            x + shift * scale + strike as f32 * glyph.offset * scale,
                            origin.y + shift * scale,
                        ),
                        glyph: ch,
                        image,
                        color,
                        style,
                        scale,
                    });
                }
            }
        }
        let bold = match style.weight {
            Weight::Bold => glyph.offset,
            Weight::Regular => 0.0,
        };
        x += (glyph.advance + bold) * scale;
    }
    x
}

pub fn draw_centered_text(
    font: &Font,
    center_x: i32,
    y: i32,
    spans: &[Span],
    out: &mut impl QuadSink,
) {
    let origin = IVec2::new(center_x - font.width(spans) / 2, y);
    draw_text(font, origin, spans, Shadow::Drawn, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_font::Slant;
    use mcrs_minecraft_gui_fixtures::gui_test_assets::corpus_font;

    mod jar {
        use super::*;

        #[test]
        fn a_scaled_glyph_covers_the_scaled_extent_from_its_pen() {
            let span = [Span::new("A", 0xFFFF_FFFF).bold().italic()];
            let extents = |scale: f32| {
                let mut out = Vec::new();
                draw_scaled_text(
                    corpus_font(),
                    IVec2::ZERO,
                    &span,
                    scale,
                    |color| color,
                    &mut out,
                );
                out.into_iter()
                    .map(|quad| match quad {
                        GuiQuad::Glyph {
                            pen,
                            image,
                            style,
                            scale,
                            ..
                        } => image
                            .corners(Vec2::ZERO, style)
                            .map(|corner| pen + corner * scale),
                        other => panic!("{other:?}"),
                    })
                    .collect::<Vec<_>>()
            };
            let four_times: Vec<_> = extents(1.0)
                .into_iter()
                .map(|corners| corners.map(|corner| corner * 4.0))
                .collect();
            assert_eq!(extents(4.0), four_times);
        }

        #[test]
        fn a_plain_string_is_drawn_as_wide_as_it_measures() {
            let font = corpus_font();
            for text in ["§lBold§r text", "a§zb", "tail§"] {
                let end = draw_str(
                    font,
                    Vec2::ZERO,
                    text,
                    0,
                    GlyphStyle::default(),
                    Shadow::Drawn,
                    &mut Vec::new(),
                );
                assert_eq!(end, font.exact_str_width(text), "{text}");
            }
            assert_eq!(font.exact_str_width("§lA"), font.advance('A', Weight::Bold));
        }

        #[test]
        fn a_space_draws_nothing_and_bold_strikes_twice() {
            let mut out = Vec::new();
            draw_text(
                corpus_font(),
                IVec2::ZERO,
                &[
                    Span::new("a b", 0xFFFF_FFFF),
                    Span::new("c", 0xFFFF_FF55).bold(),
                ],
                Shadow::Drawn,
                &mut out,
            );
            let glyphs: Vec<_> = out
                .iter()
                .map(|quad| match quad {
                    GuiQuad::Glyph { pen, glyph, .. } => (*glyph, pen.x),
                    other => panic!("{other:?}"),
                })
                .collect();
            assert_eq!(
                glyphs,
                [
                    ('a', 1.0),
                    ('a', 0.0),
                    ('b', 11.0),
                    ('b', 10.0),
                    ('c', 17.0),
                    ('c', 18.0),
                    ('c', 16.0),
                    ('c', 17.0),
                ]
            );
        }

        #[test]
        fn an_italic_span_emits_italic_glyphs_without_changing_advance() {
            let font = corpus_font();
            let mut upright = Vec::new();
            let mut italic = Vec::new();
            draw_text(
                font,
                IVec2::ZERO,
                &[Span::new("ab", 0xFFFF_FFFF)],
                Shadow::Omitted,
                &mut upright,
            );
            draw_text(
                font,
                IVec2::ZERO,
                &[Span::new("ab", 0xFFFF_FFFF).italic()],
                Shadow::Omitted,
                &mut italic,
            );
            let extract = |quads: &[GuiQuad]| -> Vec<(char, f32, Slant)> {
                quads
                    .iter()
                    .filter_map(|quad| match quad {
                        GuiQuad::Glyph {
                            pen, glyph, style, ..
                        } => Some((*glyph, pen.x, style.slant)),
                        _ => None,
                    })
                    .collect()
            };
            let upright = extract(&upright);
            let italic = extract(&italic);
            assert_eq!(upright.len(), italic.len());
            for (upright, italic) in upright.iter().zip(&italic) {
                assert_eq!(upright.2, Slant::Upright);
                assert_eq!(italic.2, Slant::Italic);
                assert_eq!((upright.0, upright.1), (italic.0, italic.1));
            }
        }
    }
}
