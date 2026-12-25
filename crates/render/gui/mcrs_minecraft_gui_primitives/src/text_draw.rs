use bevy::math::{IVec2, Vec2};

use mcrs_minecraft_font::{
    Font, Glyph, GlyphStyle, Span, Weight, missing_glyph, object_advance, styled,
};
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

fn object_shadow(fg: u32, explicit: Option<u32>, shadow: Shadow) -> u32 {
    match explicit {
        Some(sh) => {
            let alpha = (fg >> 24) * (sh >> 24) / 255;
            (alpha << 24) | (sh & 0x00FF_FFFF)
        }
        None if shadow == Shadow::Drawn => shadow_color(fg),
        None => 0,
    }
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
        let fg = tint(span.color);
        if let Some(object) = &span.object {
            if object.is_known_atlas() {
                if span.text.is_empty() {
                    continue;
                }
                let index = out.push_object(object.clone());
                let under = object_shadow(fg, span.shadow_color, shadow);
                let advance = object_advance(span.style.weight) * scale;
                for _ in span.text.chars() {
                    if under >> 24 != 0 {
                        out.push(GuiQuad::ObjectGlyph {
                            pen: Vec2::new(x + scale, origin.y as f32 + scale),
                            index,
                            color: under,
                            scale,
                        });
                    }
                    out.push(GuiQuad::ObjectGlyph {
                        pen: Vec2::new(x, origin.y as f32),
                        index,
                        color: fg,
                        scale,
                    });
                    x += advance;
                }
            } else {
                x = draw_scaled_glyphs(
                    Vec2::new(x, origin.y as f32),
                    span.text
                        .chars()
                        .map(|ch| (ch, missing_glyph(), span.style)),
                    fg,
                    shadow,
                    scale,
                    out,
                );
            }
        } else {
            x = draw_scaled_glyphs(
                Vec2::new(x, origin.y as f32),
                span.text.chars().map(|ch| (ch, font.glyph(ch), span.style)),
                fg,
                shadow,
                scale,
                out,
            );
        }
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
    draw_scaled_glyphs(
        origin,
        glyphs.map(|(ch, style)| (ch, font.glyph(ch), style)),
        color,
        shadow,
        1.0,
        out,
    )
}

fn draw_scaled_glyphs(
    origin: Vec2,
    glyphs: impl Iterator<Item = (char, Glyph, GlyphStyle)>,
    color: u32,
    shadow: Shadow,
    scale: f32,
    out: &mut impl QuadSink,
) -> f32 {
    let mut x = origin.x;
    for (ch, glyph, style) in glyphs {
        let strikes = match style.weight {
            Weight::Bold => 2,
            Weight::Regular => 1,
        };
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

        #[test]
        fn corpus_text_draws_as_wide_as_it_measures_with_bold_and_italic_glyphs() {
            a_plain_string_is_drawn_as_wide_as_it_measures();
            a_space_draws_nothing_and_bold_strikes_twice();
            an_italic_span_emits_italic_glyphs_without_changing_advance();
        }
    }

    fn object_span(atlas: &str, sprite: &str, color: u32) -> Span {
        Span {
            object: Some(mcrs_minecraft_font::AtlasObject {
                atlas: atlas.parse().unwrap(),
                sprite: sprite.parse().unwrap(),
            }),
            ..Span::new("\u{fffc}", color)
        }
    }

    fn object_quad(pen: (f32, f32), color: u32, scale: f32) -> GuiQuad {
        GuiQuad::ObjectGlyph {
            pen: Vec2::new(pen.0, pen.1),
            index: 0,
            color,
            scale,
        }
    }

    #[test]
    fn known_atlas_object_draws_single_strike_upright_and_scaled() {
        let font = Font::default();
        let fg = 0xFFFF_AA55;
        let plain = object_span("minecraft:blocks", "minecraft:block/stone", fg);
        let bold = plain.clone().bold();
        let italic = plain.clone().italic();

        let mut out = Vec::new();
        draw_text(
            &font,
            IVec2::ZERO,
            std::slice::from_ref(&plain),
            Shadow::Drawn,
            &mut out,
        );
        assert_eq!(
            out,
            [
                object_quad((1.0, 1.0), shadow_color(fg), 1.0),
                object_quad((0.0, 0.0), fg, 1.0),
            ]
        );

        out.clear();
        draw_text(
            &font,
            IVec2::ZERO,
            &[bold, plain.clone()],
            Shadow::Drawn,
            &mut out,
        );
        assert_eq!(
            out,
            [
                object_quad((1.0, 1.0), shadow_color(fg), 1.0),
                object_quad((0.0, 0.0), fg, 1.0),
                object_quad((10.0, 1.0), shadow_color(fg), 1.0),
                object_quad((9.0, 0.0), fg, 1.0),
            ]
        );

        let mut upright = Vec::new();
        let mut slanted = Vec::new();
        draw_text(
            &font,
            IVec2::ZERO,
            std::slice::from_ref(&plain),
            Shadow::Omitted,
            &mut upright,
        );
        draw_text(&font, IVec2::ZERO, &[italic], Shadow::Omitted, &mut slanted);
        assert_eq!(slanted, upright);

        out.clear();
        draw_scaled_text(
            &font,
            IVec2::ZERO,
            &[plain.clone(), plain.clone().bold(), plain],
            2.0,
            |color| color,
            &mut out,
        );
        assert_eq!(
            out,
            [
                object_quad((2.0, 2.0), shadow_color(fg), 2.0),
                object_quad((0.0, 0.0), fg, 2.0),
                object_quad((18.0, 2.0), shadow_color(fg), 2.0),
                object_quad((16.0, 0.0), fg, 2.0),
                object_quad((36.0, 2.0), shadow_color(fg), 2.0),
                object_quad((34.0, 0.0), fg, 2.0),
            ]
        );
    }

    #[test]
    fn known_atlas_object_resolves_explicit_and_faded_shadow_colors() {
        let font = Font::default();
        let fg = 0xFFFF_AA55;
        let plain = object_span("minecraft:blocks", "minecraft:block/stone", fg);
        let with_shadow = |shadow_color| Span {
            shadow_color,
            ..plain.clone()
        };

        let mut out = Vec::new();
        draw_text(
            &font,
            IVec2::ZERO,
            &[with_shadow(Some(0)), with_shadow(Some(0x00FF_0000))],
            Shadow::Drawn,
            &mut out,
        );
        assert_eq!(
            out,
            [
                object_quad((0.0, 0.0), fg, 1.0),
                object_quad((8.0, 0.0), fg, 1.0)
            ]
        );

        out.clear();
        draw_text(
            &font,
            IVec2::ZERO,
            &[with_shadow(Some(0xFFFF_0000))],
            Shadow::Omitted,
            &mut out,
        );
        assert_eq!(
            out,
            [
                object_quad((1.0, 1.0), 0xFFFF_0000, 1.0),
                object_quad((0.0, 0.0), fg, 1.0)
            ]
        );

        let half_fg = 0x80FF_FFFF;
        out.clear();
        draw_tinted_text(
            &font,
            IVec2::ZERO,
            &[with_shadow(Some(0x80FF_0000))],
            |_| half_fg,
            &mut out,
        );
        assert_eq!(
            out,
            [
                object_quad((1.0, 1.0), 0x40FF_0000, 1.0),
                object_quad((0.0, 0.0), half_fg, 1.0)
            ]
        );

        out.clear();
        draw_tinted_text(
            &font,
            IVec2::ZERO,
            &[with_shadow(Some(0xFFFF_0000)), plain],
            |_| 0x00FF_FFFF,
            &mut out,
        );
        assert_eq!(
            out,
            [
                object_quad((0.0, 0.0), 0x00FF_FFFF, 1.0),
                object_quad((8.0, 0.0), 0x00FF_FFFF, 1.0)
            ]
        );
    }

    #[test]
    fn unknown_atlas_object_draws_missing_glyph_with_bold_strikes_and_italic() {
        let font = Font::default();
        let fg = 0xFFFF_FFFF;
        let sh = shadow_color(fg);
        let style = GlyphStyle {
            weight: Weight::Bold,
            slant: Slant::Italic,
        };
        let span = Span {
            style,
            ..object_span("minecraft:no_such_atlas", "minecraft:block/stone", fg)
        };
        let image = missing_glyph().image.unwrap();
        let mut out = Vec::new();
        draw_text(
            &font,
            IVec2::ZERO,
            &[span, Span::new("x", fg)],
            Shadow::Drawn,
            &mut out,
        );
        let missing = |x, y, color| GuiQuad::Glyph {
            pen: Vec2::new(x, y),
            glyph: '\u{fffc}',
            image,
            color,
            style,
            scale: 1.0,
        };
        let plain = |x, y, color| GuiQuad::Glyph {
            pen: Vec2::new(x, y),
            glyph: 'x',
            image,
            color,
            style: GlyphStyle::default(),
            scale: 1.0,
        };
        assert_eq!(
            out,
            [
                missing(1.0, 1.0, sh),
                missing(2.0, 1.0, sh),
                missing(0.0, 0.0, fg),
                missing(1.0, 0.0, fg),
                plain(8.0, 1.0, sh),
                plain(7.0, 0.0, fg),
            ]
        );
    }
}
