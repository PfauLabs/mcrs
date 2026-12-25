use bevy::log::warn;
use bevy::math::{DMat4, DVec3, IVec2, Vec2, Vec3};
use mcrs_minecraft_block_entity::{SignText, Text as StoredText};
use mcrs_minecraft_client_column_cache::{SignFamily, SignMount};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_text::IntoText;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_font::{
    ClientLanguage, Font, ImageSource, Span, Weight, Wrap, missing_glyph, object_advance,
    text_spans, wrap,
};
use mcrs_minecraft_gui_primitives::{Shadow, draw_glyphs};
use mcrs_minecraft_gui_scene::GuiQuad;

pub const FULL_BRIGHT_LIGHT: u32 = 15_728_880;
pub const BLACK_GLOW_OUTLINE: u32 = 0xFFF0_EBCC;
pub const OUTLINE_DISTANCE_SQUARED: f64 = 256.0;
const LINE_LIFT: f64 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
}

pub fn line_height(family: SignFamily) -> i32 {
    match family {
        SignFamily::Standing => 10,
        SignFamily::Hanging => 9,
    }
}

pub fn max_line_width(family: SignFamily) -> i32 {
    match family {
        SignFamily::Standing => 90,
        SignFamily::Hanging => 60,
    }
}

pub fn text_matrix(family: SignFamily, mount: SignMount, angle: f32, side: Side) -> DMat4 {
    let turn = DMat4::from_rotation_y(-f64::from(angle).to_radians());
    let back = match side {
        Side::Front => DMat4::IDENTITY,
        Side::Back => DMat4::from_rotation_y(std::f64::consts::PI),
    };
    let at = |x: f64, y: f64, z: f64| DMat4::from_translation(DVec3::new(x, y, z));
    match family {
        SignFamily::Standing => {
            let k = 0.010_416_667_f64;
            let wall = match mount {
                SignMount::Wall => at(0.0, -0.3125, -0.4375),
                SignMount::Ground | SignMount::Ceiling => DMat4::IDENTITY,
            };
            at(0.5, 0.5, 0.5)
                * turn
                * wall
                * back
                * at(0.0, 0.333_333_34, 0.046_666_667)
                * DMat4::from_scale(DVec3::new(k, -k, k))
        }
        SignFamily::Hanging => {
            let k = 0.0140625_f64;
            at(0.5, 0.9375, 0.5)
                * turn
                * at(0.0, -0.3125, 0.0)
                * back
                * at(0.0, -0.32, 0.073)
                * DMat4::from_scale(DVec3::new(k, -k, k))
        }
    }
}

pub fn line_origin(index: i32, height: i32, width: i32) -> IVec2 {
    IVec2::new(-(width / 2), index * height - (4 * height) / 2)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DyeColors {
    pub bright: u32,
    pub dark: u32,
}

pub fn dye_colors(dye: &str) -> DyeColors {
    let bright: u32 = match dye {
        "white" => 0xFFFF_FFFF,
        "orange" => 0xFFFF_681F,
        "magenta" => 0xFFFF_00FF,
        "light_blue" => 0xFF9A_C0CD,
        "yellow" => 0xFFFF_FF00,
        "lime" => 0xFFBF_FF00,
        "pink" => 0xFFFF_69B4,
        "gray" => 0xFF80_8080,
        "light_gray" => 0xFFD3_D3D3,
        "cyan" => 0xFF00_FFFF,
        "purple" => 0xFFA0_20F0,
        "blue" => 0xFF00_00FF,
        "brown" => 0xFF8B_4513,
        "green" => 0xFF00_FF00,
        "red" => 0xFFFF_0000,
        _ => 0xFF00_0000,
    };
    let dark = |shift: u32| (((bright >> shift) & 0xFF) * 4 / 10) << shift;
    DyeColors {
        bright,
        dark: 0xFF00_0000 | dark(16) | dark(8) | dark(0),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sight {
    Naked,
    Spyglass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineRange {
    Near,
    Far,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glow {
    Plain,
    Glowing,
}

pub fn outline_range(camera: Option<DVec3>, block: BlockPos, sight: Sight) -> OutlineRange {
    let near = sight == Sight::Spyglass
        || camera.is_some_and(|camera| {
            let centre = DVec3::new(
                f64::from(block.x) + 0.5,
                f64::from(block.y) + 0.5,
                f64::from(block.z) + 0.5,
            );
            camera.distance_squared(centre) < OUTLINE_DISTANCE_SQUARED
        });
    if near {
        OutlineRange::Near
    } else {
        OutlineRange::Far
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint {
    pub color: u32,
    pub outline: Option<u32>,
    pub light: u32,
}

pub fn paint(dye: &str, glow: Glow, range: OutlineRange, block_light: u32) -> Paint {
    let DyeColors { bright, dark } = dye_colors(dye);
    if glow == Glow::Plain {
        return Paint {
            color: dark,
            outline: None,
            light: block_light,
        };
    }
    let outline = if dye_is_black(dye) {
        Some(BLACK_GLOW_OUTLINE)
    } else {
        (range == OutlineRange::Near).then_some(dark)
    };
    Paint {
        color: bright,
        outline,
        light: FULL_BRIGHT_LIGHT,
    }
}

pub fn dye_is_black(dye: &str) -> bool {
    dye_colors(dye).bright == 0xFF00_0000
}

pub fn packed_light(block: u8, sky: u8) -> u32 {
    u32::from(block) * 16 + u32::from(sky) * 1_048_576
}

pub fn selected(side: &SignText, filtering: bool) -> &[StoredText] {
    match (&side.filtered_messages, filtering) {
        (Some(filtered), true) => filtered,
        _ => &side.messages,
    }
}

fn component(stored: &StoredText) -> Text<Named> {
    match stored {
        StoredText::Plain(text) => Text::text(text.clone()),
        StoredText::Rich(tag) => match mcrs_minecraft_nbt_serde::from_tag(tag.clone()) {
            Ok(text) => text,
            Err(error) => {
                warn!("a sign line is not a text component: {error}");
                "".into_text()
            }
        },
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub spans: Vec<Span>,
    pub width: i32,
    pub origin: IVec2,
}

pub fn lines(
    side: &SignText,
    filtering: bool,
    family: SignFamily,
    color: u32,
    font: &Font,
    language: &ClientLanguage,
) -> Vec<Line> {
    let height = line_height(family);
    let mut messages: Vec<Option<&StoredText>> =
        selected(side, filtering).iter().map(Some).collect();
    messages.resize(4, None);
    messages
        .into_iter()
        .take(4)
        .enumerate()
        .map(|(index, message)| {
            let spans = message
                .map(|message| text_spans(&component(message), language, color))
                .unwrap_or_default();
            let mut rows = Vec::new();
            wrap(
                &spans,
                max_line_width(family),
                Wrap::Tooltip,
                font,
                &mut rows,
            );
            let spans = rows.into_iter().next().unwrap_or_default();
            let width = font.width(&spans);
            Line {
                origin: line_origin(index as i32, height, width),
                spans,
                width,
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignQuad {
    pub corners: [Vec3; 4],
    pub glyph: char,
    pub source: ImageSource,
    pub color: u32,
    pub light: u32,
}

const OUTLINE_OFFSETS: [IVec2; 8] = [
    IVec2::new(-1, -1),
    IVec2::new(0, -1),
    IVec2::new(1, -1),
    IVec2::new(-1, 0),
    IVec2::new(1, 0),
    IVec2::new(-1, 1),
    IVec2::new(0, 1),
    IVec2::new(1, 1),
];

pub fn quads(font: &Font, lines: &[Line], matrix: &DMat4, paint: &Paint, out: &mut Vec<SignQuad>) {
    for line in lines {
        let outline = paint
            .outline
            .into_iter()
            .flat_map(|color| OUTLINE_OFFSETS.map(|shift| (shift, 0.0, Some(color))));
        for (shift, lift, forced) in outline.chain([(IVec2::ZERO, LINE_LIFT, None)]) {
            let start = (line.origin + shift).as_vec2();
            span_quads(
                font,
                &line.spans,
                start,
                forced,
                lift,
                (matrix, paint.light),
                out,
            );
        }
    }
}

pub fn span_quads(
    font: &Font,
    spans: &[Span],
    start: Vec2,
    forced: Option<u32>,
    lift: f64,
    (matrix, light): (&DMat4, u32),
    out: &mut Vec<SignQuad>,
) {
    let mut glyphs = Vec::new();
    let mut x = start.x;
    for span in spans {
        let color = forced.unwrap_or(span.color);
        if let Some(object) = &span.object {
            if object.is_known_atlas() {
                x += object_advance(span.style.weight) * span.text.chars().count() as f32;
                continue;
            }
            let glyph = missing_glyph();
            let strikes = match span.style.weight {
                Weight::Bold => 2,
                Weight::Regular => 1,
            };
            let step = glyph.advance
                + match span.style.weight {
                    Weight::Bold => glyph.offset,
                    Weight::Regular => 0.0,
                };
            for ch in span.text.chars() {
                if let Some(image) = glyph.image {
                    for strike in 0..strikes {
                        glyphs.push(GuiQuad::Glyph {
                            pen: Vec2::new(x + strike as f32 * glyph.offset, start.y),
                            glyph: ch,
                            image,
                            color,
                            style: span.style,
                            scale: 1.0,
                        });
                    }
                }
                x += step;
            }
            continue;
        }
        let chars = span.text.chars().map(|ch| (ch, span.style));
        x = draw_glyphs(
            font,
            Vec2::new(x, start.y),
            chars,
            color,
            Shadow::Omitted,
            &mut glyphs,
        );
    }
    for quad in &glyphs {
        let GuiQuad::Glyph {
            pen,
            glyph,
            image,
            color,
            style,
            scale: _,
        } = *quad
        else {
            continue;
        };
        let [top_left, top_right, bottom_right, bottom_left] = image.corners(pen, style);
        let corner = |at: Vec2| {
            let point = DVec3::new(f64::from(at.x), f64::from(at.y), lift);
            matrix.transform_point3(point).as_vec3()
        };
        out.push(SignQuad {
            corners: [
                corner(top_left),
                corner(bottom_left),
                corner(bottom_right),
                corner(top_right),
            ],
            glyph,
            source: image.source,
            color,
            light,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_client_column_cache::yaw_of;
    use mcrs_minecraft_font::{GlyphStyle, Slant, Weight};
    use mcrs_minecraft_gui_fixtures::gui_test_assets::{corpus_font, corpus_language};
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Artefact {
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    enum Case {
        Constants {
            sign_line_height: i32,
            sign_max_line_width: i32,
            hanging_line_height: i32,
            hanging_max_line_width: i32,
            full_bright_light: i64,
            black_glow_outline_color: i32,
            outline_distance_squared: f64,
        },
        DyeColors {
            dye: String,
            bright: i32,
            dark: i32,
        },
        Transform {
            family: String,
            attachment: String,
            state: String,
            side: String,
            matrix: [[f64; 4]; 4],
        },
        Layout {
            family: String,
            lines: Vec<LayoutLine>,
        },
        Paint {
            family: String,
            dye: String,
            glowing: bool,
            outline_in_range: bool,
            color: i32,
            outline_color: i32,
            light: u32,
            input_light: u32,
        },
        Filtering {
            filtering_enabled: bool,
            lines: Vec<String>,
        },
        Styles {},
        StylesInherited {},
    }

    #[derive(Deserialize)]
    struct LayoutLine {
        advance_total: i32,
        x: f64,
        y: f64,
    }

    fn cases() -> Vec<Case> {
        serde_json::from_str::<Artefact>(&mcrs_minecraft_fixtures::fixture("sign_text").text())
            .unwrap()
            .cases
    }

    fn family_of(name: &str) -> SignFamily {
        match name {
            "standing" => SignFamily::Standing,
            "hanging" => SignFamily::Hanging,
            other => panic!("{other}"),
        }
    }

    #[test]
    fn sign_test_001_constants() {
        let mut seen = false;
        for case in cases() {
            if let Case::Constants {
                sign_line_height,
                sign_max_line_width,
                hanging_line_height,
                hanging_max_line_width,
                full_bright_light,
                black_glow_outline_color,
                outline_distance_squared,
            } = case
            {
                seen = true;
                assert_eq!(line_height(SignFamily::Standing), sign_line_height);
                assert_eq!(max_line_width(SignFamily::Standing), sign_max_line_width);
                assert_eq!(line_height(SignFamily::Hanging), hanging_line_height);
                assert_eq!(max_line_width(SignFamily::Hanging), hanging_max_line_width);
                assert_eq!(i64::from(FULL_BRIGHT_LIGHT), full_bright_light);
                assert_eq!(BLACK_GLOW_OUTLINE, black_glow_outline_color as u32);
                assert_eq!(OUTLINE_DISTANCE_SQUARED, outline_distance_squared);
            }
        }
        assert!(seen);
    }

    #[test]
    fn sign_test_001_dye_colours() {
        let mut rows = 0;
        for case in cases() {
            if let Case::DyeColors { dye, bright, dark } = case {
                assert_eq!(
                    dye_colors(&dye),
                    DyeColors {
                        bright: bright as u32,
                        dark: dark as u32
                    },
                    "{dye}"
                );
                rows += 1;
            }
        }
        assert_eq!(rows, 16);
    }

    #[test]
    fn sign_test_001_text_matrices() {
        let mut rows = 0;
        for case in cases() {
            let Case::Transform {
                family,
                attachment,
                state,
                side,
                matrix,
            } = case
            else {
                continue;
            };
            let mount = match attachment.as_str() {
                "ground" => SignMount::Ground,
                "wall" => SignMount::Wall,
                "ceiling" => SignMount::Ceiling,
                other => panic!("{other}"),
            };
            let angle = match mount {
                SignMount::Wall => yaw_of(&state).unwrap(),
                _ => state.parse::<f32>().unwrap() * 22.5,
            };
            let side_of = if side == "front" {
                Side::Front
            } else {
                Side::Back
            };
            let got = text_matrix(family_of(&family), mount, angle, side_of);
            for (row, expected) in matrix.iter().enumerate() {
                for (column, expected) in expected.iter().enumerate() {
                    let value = got.col(column)[row];
                    assert!(
                        (value - expected).abs() < 1e-6,
                        "{family} {attachment} {state} {side} [{row}][{column}]: {value} vs {expected}"
                    );
                }
            }
            rows += 1;
        }
        assert_eq!(rows, 80);
    }

    #[test]
    fn sign_test_001_line_positions() {
        let mut rows = 0;
        for case in cases() {
            let Case::Layout { family, lines } = case else {
                continue;
            };
            let height = line_height(family_of(&family));
            for (index, line) in lines.iter().enumerate() {
                let at = line_origin(index as i32, height, line.advance_total);
                assert_eq!(
                    (f64::from(at.x), f64::from(at.y)),
                    (line.x, line.y),
                    "{family} line {index} width {}",
                    line.advance_total
                );
            }
            rows += 1;
        }
        assert_eq!(rows, 4);
    }

    #[test]
    fn sign_test_001_colours_outline_and_light() {
        let mut rows = 0;
        for case in cases() {
            let Case::Paint {
                family,
                dye,
                glowing,
                outline_in_range,
                color,
                outline_color,
                light,
                input_light,
            } = case
            else {
                continue;
            };
            assert!(matches!(family.as_str(), "standing" | "hanging"));
            let got = paint(
                &dye,
                if glowing { Glow::Glowing } else { Glow::Plain },
                if outline_in_range {
                    OutlineRange::Near
                } else {
                    OutlineRange::Far
                },
                input_light,
            );
            assert_eq!(
                got.color, color as u32,
                "{dye} {glowing} {outline_in_range}"
            );
            assert_eq!(
                got.outline.unwrap_or(0),
                outline_color as u32,
                "{dye} {glowing} {outline_in_range}"
            );
            assert_eq!(got.light, light, "{dye} {glowing} {outline_in_range}");
            rows += 1;
        }
        assert_eq!(rows, 128);
    }

    fn plain(text: &str) -> StoredText {
        StoredText::Plain(text.to_owned())
    }

    #[test]
    fn sign_test_001_filtering_selects_one_of_two_lists() {
        let mut rows = 0;
        for case in cases() {
            let Case::Filtering {
                filtering_enabled,
                lines,
            } = case
            else {
                continue;
            };
            let side = SignText {
                messages: ["raw1", "raw2", "raw3", "raw4"].map(plain).to_vec(),
                filtered_messages: Some(["cln1", "cln2", "cln3", "cln4"].map(plain).to_vec()),
                ..SignText::default()
            };
            let shown: Vec<_> = selected(&side, filtering_enabled)
                .iter()
                .map(|text| match text {
                    StoredText::Plain(text) => text.clone(),
                    StoredText::Rich(_) => panic!(),
                })
                .collect();
            assert_eq!(shown, lines);
            rows += 1;
        }
        assert_eq!(rows, 2);
    }

    #[test]
    fn a_side_with_no_filtered_messages_shows_its_messages_either_way() {
        let side = SignText {
            messages: ["a", "b", "c", "d"].map(plain).to_vec(),
            ..SignText::default()
        };
        assert_eq!(selected(&side, true), selected(&side, false));
    }

    #[test]
    fn the_outline_range_is_sixteen_blocks_or_a_spyglass() {
        let block = BlockPos::new(0, 0, 0);
        let at = |x: f64| Some(DVec3::new(x, 0.5, 0.5));
        let range = |camera, sight| outline_range(camera, block, sight);
        assert_eq!(range(at(15.4), Sight::Naked), OutlineRange::Near);
        assert_eq!(range(at(16.6), Sight::Naked), OutlineRange::Far);
        assert_eq!(range(None, Sight::Naked), OutlineRange::Far);
        assert_eq!(range(at(40.0), Sight::Spyglass), OutlineRange::Near);
    }

    mod jar {
        use super::*;

        fn side(messages: [&str; 4]) -> SignText {
            SignText {
                messages: messages.map(plain).to_vec(),
                ..SignText::default()
            }
        }

        #[test]
        fn a_message_shows_only_the_first_row_of_its_wrap() {
            let font = corpus_font();
            let wide = "wide wide wide wide wide wide wide wide";
            let got = lines(
                &side(["Hello", wide, "", "x"]),
                false,
                SignFamily::Standing,
                0xFF00_0000,
                font,
                corpus_language(),
            );
            assert_eq!(got.len(), 4);
            assert_eq!(got[0].width, font.str_width("Hello"));
            assert!(got[1].width <= 90 && got[1].width > 60, "{}", got[1].width);
            assert_eq!(got[2].spans, []);
            assert_eq!(got[2].origin, IVec2::new(0, 0));
            let hanging = lines(
                &side(["", wide, "", ""]),
                false,
                SignFamily::Hanging,
                0xFF00_0000,
                font,
                corpus_language(),
            );
            assert!(hanging[1].width <= 60);
        }

        #[test]
        fn style_colour_replaces_default_and_untranslated_key_shows_as_key() {
            let font = corpus_font();
            let mut compound = mcrs_minecraft_nbt::nbt_tag::NbtCompound::new();
            compound.put_string("text", "red".to_owned());
            compound.put_string("color", "red".to_owned());
            let mut translated = mcrs_minecraft_nbt::nbt_tag::NbtCompound::new();
            translated.put_string("translate", "sign.x.y".to_owned());
            let mut side = side(["", "", "", ""]);
            side.messages[0] =
                StoredText::Rich(mcrs_minecraft_nbt::nbt_tag::NbtTag::Compound(compound));
            side.messages[1] =
                StoredText::Rich(mcrs_minecraft_nbt::nbt_tag::NbtTag::Compound(translated));
            let lines = lines(
                &side,
                false,
                SignFamily::Standing,
                0xFF11_1111,
                font,
                corpus_language(),
            );
            assert_eq!(lines[0].spans, [Span::new("red", 0xFFFF_5555)]);
            assert_eq!(lines[1].spans, [Span::new("sign.x.y", 0xFF11_1111)]);
        }

        #[test]
        fn a_child_inherits_colour_and_bold_and_a_missing_key_shows_its_fallback() {
            let font = corpus_font();
            let nbt = |entries: &[(&str, &str)]| {
                let mut compound = mcrs_minecraft_nbt::nbt_tag::NbtCompound::new();
                for (key, value) in entries {
                    compound.put_string(key, (*value).to_owned());
                }
                compound
            };
            let mut parent = nbt(&[("text", "p"), ("color", "red")]);
            parent.put_byte("bold", 1);
            let child = nbt(&[("text", "c")]);
            parent.put_list(
                "extra",
                vec![mcrs_minecraft_nbt::nbt_tag::NbtTag::Compound(child)],
            );
            let fallback = nbt(&[("translate", "sign.x.y"), ("fallback", "fallback text")]);
            let mut side = side(["", "", "", ""]);
            side.messages[0] =
                StoredText::Rich(mcrs_minecraft_nbt::nbt_tag::NbtTag::Compound(parent));
            side.messages[1] =
                StoredText::Rich(mcrs_minecraft_nbt::nbt_tag::NbtTag::Compound(fallback));
            let got = lines(
                &side,
                false,
                SignFamily::Standing,
                0xFF11_1111,
                font,
                corpus_language(),
            );
            assert_eq!(got[0].spans, [Span::new("pc", 0xFFFF_5555).bold()]);
            assert_eq!(got[1].spans, [Span::new("fallback text", 0xFF11_1111)]);
        }

        #[test]
        fn the_glyph_quads_of_a_side_face_the_viewer_of_that_side() {
            let font = corpus_font();
            let line = Line {
                spans: vec![Span::new("a", 0xFF00_0000)],
                width: 0,
                origin: IVec2::ZERO,
            };
            let paint = Paint {
                color: 0xFF00_0000,
                outline: None,
                light: 0,
            };
            for family in [SignFamily::Standing, SignFamily::Hanging] {
                for (side, viewer) in [(Side::Front, Vec3::Z), (Side::Back, Vec3::NEG_Z)] {
                    let matrix = text_matrix(family, SignMount::Ground, 0.0, side);
                    let mut out = Vec::new();
                    quads(font, std::slice::from_ref(&line), &matrix, &paint, &mut out);
                    assert!(!out.is_empty());
                    for quad in &out {
                        let [a, b, c, _] = quad.corners;
                        let normal = (b - a).cross(c - a);
                        assert!(normal.dot(viewer) > 0.0, "{family:?} {side:?}: {normal}");
                    }
                }
            }
        }

        #[test]
        fn a_glowing_line_is_drawn_under_its_outline_copies_and_a_missing_glyph_is_a_frame() {
            let font = corpus_font();
            let line = Line {
                spans: vec![
                    Span::new("a\u{e000}", 0xFF00_00FF),
                    Span::new("ж", 0xFF00_00FF).bold(),
                ],
                width: 0,
                origin: IVec2::ZERO,
            };
            let paint = Paint {
                color: 0xFF00_00FF,
                outline: Some(0xFF11_2233),
                light: FULL_BRIGHT_LIGHT,
            };
            let mut out = Vec::new();
            quads(font, &[line], &DMat4::IDENTITY, &paint, &mut out);
            assert_eq!(out.len(), 9 * 4);
            assert!(out[..32].iter().all(|quad| quad.color == 0xFF11_2233));
            let line = &out[32..];
            assert!(line.iter().all(|quad| quad.color == 0xFF00_00FF));
            assert!(matches!(line[0].source, ImageSource::Bitmap { .. }));
            assert_eq!(line[1].source, ImageSource::Missing);
            assert_eq!(line[1].corners[0].x, font.advance('a', Weight::Regular));
            assert!(matches!(line[2].source, ImageSource::Bitmap { .. }));
            assert_eq!(line[3].corners[0].x - line[2].corners[0].x, 1.0);
            assert!(line[0].corners[0].z > out[0].corners[0].z);
        }

        #[test]
        fn an_italic_sign_span_shears_top_and_bottom_corners() {
            let font = corpus_font();
            let mut upright = Vec::new();
            let mut italic = Vec::new();
            span_quads(
                font,
                &[Span::new("A", 0xFF00_0000)],
                Vec2::ZERO,
                None,
                0.0,
                (&DMat4::IDENTITY, 0),
                &mut upright,
            );
            span_quads(
                font,
                &[Span::new("A", 0xFF00_0000).italic()],
                Vec2::ZERO,
                None,
                0.0,
                (&DMat4::IDENTITY, 0),
                &mut italic,
            );
            assert_eq!(upright.len(), 1);
            assert_eq!(italic.len(), 1);
            let image = font.glyph('A').image.unwrap();
            let slanted = image.corners(
                Vec2::ZERO,
                GlyphStyle {
                    slant: Slant::Italic,
                    ..GlyphStyle::default()
                },
            );
            let straight = image.corners(Vec2::ZERO, GlyphStyle::default());
            for (sign_corner, glyph_corner) in [(0, 0), (1, 3), (2, 2), (3, 1)] {
                assert_eq!(
                    italic[0].corners[sign_corner].x - upright[0].corners[sign_corner].x,
                    slanted[glyph_corner].x - straight[glyph_corner].x,
                );
            }
        }
    }

    #[test]
    fn span_quads_advances_known_atlas_and_draws_missing_for_unknown_atlas() {
        use mcrs_minecraft_font::AtlasObject;

        let font = Font::default();
        let object = |atlas: &str| Span {
            object: Some(AtlasObject {
                atlas: atlas.parse().unwrap(),
                sprite: "minecraft:block/stone".parse().unwrap(),
            }),
            ..Span::new("\u{fffc}", 0xFF00_0000)
        };
        let quad = |corners: [(f32, f32); 4], glyph, color, lift: f32, light| SignQuad {
            corners: corners.map(|(x, y)| Vec3::new(x, y, lift)),
            glyph,
            source: ImageSource::Missing,
            color,
            light,
        };
        let mut known_out = Vec::new();
        span_quads(
            &font,
            &[
                object("minecraft:blocks"),
                object("minecraft:items").bold(),
                Span::new("a", 0xFF00_0000),
            ],
            Vec2::ZERO,
            None,
            0.0,
            (&DMat4::IDENTITY, 0),
            &mut known_out,
        );
        assert_eq!(
            known_out,
            [quad(
                [(17.0, 0.0), (17.0, 8.0), (22.0, 8.0), (22.0, 0.0)],
                'a',
                0xFF00_0000,
                0.0,
                0,
            )]
        );

        let mut unknown_out = Vec::new();
        span_quads(
            &font,
            &[
                object("minecraft:no_such_atlas"),
                object("minecraft:no_such_atlas").bold(),
                object("minecraft:no_such_atlas").italic(),
                Span::new("b", 0xFF00_0000),
            ],
            Vec2::ZERO,
            Some(0xFFAA_BBCC),
            0.25,
            (&DMat4::IDENTITY, 77),
            &mut unknown_out,
        );
        assert_eq!(
            unknown_out,
            [
                quad(
                    [(0.0, 0.0), (0.0, 8.0), (5.0, 8.0), (5.0, 0.0)],
                    '\u{fffc}',
                    0xFFAA_BBCC,
                    0.25,
                    77,
                ),
                quad(
                    [(5.9, -0.1), (5.9, 8.1), (11.1, 8.1), (11.1, -0.1)],
                    '\u{fffc}',
                    0xFFAA_BBCC,
                    0.25,
                    77,
                ),
                quad(
                    [(6.9, -0.1), (6.9, 8.1), (12.1, 8.1), (12.1, -0.1)],
                    '\u{fffc}',
                    0xFFAA_BBCC,
                    0.25,
                    77,
                ),
                quad(
                    [(14.0, 0.0), (12.0, 8.0), (17.0, 8.0), (19.0, 0.0)],
                    '\u{fffc}',
                    0xFFAA_BBCC,
                    0.25,
                    77,
                ),
                quad(
                    [(19.0, 0.0), (19.0, 8.0), (24.0, 8.0), (24.0, 0.0)],
                    'b',
                    0xFFAA_BBCC,
                    0.25,
                    77,
                ),
            ]
        );
    }
}
