use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::corpus::font_of_one_provider;
use mcrs_minecraft_font::{Font, FontOptions, ImageSource, Span, Toggle, Weight};
use mcrs_minecraft_gui_atlas::inflate_zip;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use serde::Deserialize;

#[derive(Deserialize)]
struct Dump {
    configs: Vec<Config>,
}

#[derive(Deserialize)]
struct Config {
    providers: Vec<Provider>,
    fallback_index: usize,
    glyphs: Vec<Entry>,
    #[serde(default)]
    winners: Vec<String>,
    #[serde(default)]
    bitmap_advances: BTreeMap<usize, Vec<String>>,
    #[serde(default)]
    unihex_widths: Vec<UnihexWidths>,
    #[serde(default)]
    strings: Vec<Measured>,
}

#[derive(Deserialize)]
struct Provider {
    index: usize,
    kind: String,
}

#[derive(Deserialize)]
struct Entry {
    cp: String,
    provider: usize,
    advance: f32,
    advance_bold: f32,
    bold_offset: f32,
    shadow_offset: f32,
    pixels: Option<[u32; 2]>,
    r#box: Option<[f32; 4]>,
}

#[derive(Deserialize)]
struct UnihexWidths {
    widths: Vec<WidthCount>,
}

#[derive(Deserialize)]
struct WidthCount {
    pixel_width: i32,
    count: usize,
    first: String,
}

#[derive(Deserialize)]
struct Measured {
    style: String,
    text: String,
    sum: f32,
    width: i32,
    string_width: Option<i32>,
    #[serde(default)]
    runs: Vec<Run>,
}

#[derive(Deserialize)]
struct Run {
    text: String,
    bold: bool,
}

static DUMP: LazyLock<Option<Dump>> =
    LazyLock::new(|| serde_json::from_str(&mcrs_minecraft_fixtures::fixture("font").text()).ok());

static FONTS: LazyLock<Option<[Font; 3]>> = LazyLock::new(|| {
    let load = |uniform, jp| {
        Font::load(
            ResourceSet::corpus().ok()?.files(),
            FontOptions { uniform, jp },
            inflate_zip,
        )
        .ok()
        .map(|loaded| loaded.font)
    };
    Some([
        load(Toggle::Off, Toggle::Off)?,
        load(Toggle::On, Toggle::Off)?,
        load(Toggle::Off, Toggle::On)?,
    ])
});

fn dump() -> Option<&'static Dump> {
    DUMP.as_ref()
}

fn font_of(config: usize) -> Option<&'static Font> {
    let [plain, uniform, jp] = FONTS.as_ref()?;
    match config {
        0 => Some(plain),
        1 | 3 => Some(uniform),
        _ => Some(jp),
    }
}

fn code_point(text: &str) -> Option<char> {
    let digits = text.strip_prefix("U+").unwrap_or(text);
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some(char::from_u32(value).unwrap_or('\u{FFFD}'))
}

fn text_of(code_points: &str) -> Option<String> {
    code_points.split_whitespace().map(code_point).collect()
}

#[derive(Debug, PartialEq)]
enum Class {
    Space,
    Bitmap(usize),
    Unifont,
    Missing,
}

fn class_of(font: &Font, ch: char) -> Option<Class> {
    match font.glyph(ch).image.map(|image| image.source) {
        None => Some(Class::Space),
        Some(ImageSource::Bitmap { source, .. }) => font
            .bitmap_pages()
            .position(|(index, _)| index == source)
            .map(Class::Bitmap),
        Some(ImageSource::Unifont { .. }) => Some(Class::Unifont),
        Some(ImageSource::Missing) => Some(Class::Missing),
    }
}

fn expected_class(config: &Config, index: usize) -> Option<Class> {
    if index == config.fallback_index {
        return Some(Class::Missing);
    }
    let provider = config.providers.iter().find(|p| p.index == index)?;
    match provider.kind.as_str() {
        "space" => Some(Class::Space),
        "unihex" => Some(Class::Unifont),
        "bitmap" => Some(Class::Bitmap(
            config
                .providers
                .iter()
                .filter(|p| p.kind == "bitmap" && p.index < index)
                .count(),
        )),
        _ => None,
    }
}

#[test]
fn every_dumped_glyph_has_the_provider_advances_offsets_and_box_of_the_game() {
    for (at, config) in dump().unwrap().configs.iter().enumerate() {
        let font = font_of(at).unwrap();
        for entry in &config.glyphs {
            let ch = code_point(&entry.cp).unwrap();
            let surrogate = u32::from_str_radix(&entry.cp[2..], 16)
                .is_ok_and(|value| (0xD800..=0xDFFF).contains(&value));
            if surrogate {
                continue;
            }
            let glyph = font.glyph(ch);
            let name = format!("configuration {at}, {}", entry.cp);
            assert_eq!(
                class_of(font, ch),
                expected_class(config, entry.provider),
                "{name}"
            );
            assert_eq!(glyph.advance, entry.advance, "{name}");
            assert_eq!(font.advance(ch, Weight::Bold), entry.advance_bold, "{name}");
            assert_eq!(glyph.offset, entry.bold_offset, "{name}");
            assert_eq!(glyph.offset, entry.shadow_offset, "{name}");
            let size = glyph.image.map(|image| match image.source {
                ImageSource::Bitmap { texels, .. } => {
                    [texels.width() as u32, texels.height() as u32]
                }
                ImageSource::Unifont { columns, .. } => [columns, 16],
                ImageSource::Missing => [5, 8],
            });
            assert_eq!(size, entry.pixels, "{name}");
            let bounds = glyph
                .image
                .map(|image| [image.left, image.right, image.top, image.bottom]);
            assert_eq!(bounds, entry.r#box, "{name}");
        }
    }
}

#[test]
fn every_code_point_of_the_basic_plane_is_drawn_by_the_provider_the_game_picks() {
    let config = &dump().unwrap().configs[0];
    let font = font_of(0).unwrap();
    let mut checked = 0;
    for run in config.winners.iter().flat_map(|row| row.split_whitespace()) {
        let (range, index) = run.split_once(':').unwrap();
        let (first, last) = range.split_once('-').unwrap();
        let expected = expected_class(config, index.parse().unwrap());
        for value in
            u32::from_str_radix(first, 16).unwrap()..=u32::from_str_radix(last, 16).unwrap()
        {
            if let Some(ch) = char::from_u32(value) {
                assert_eq!(class_of(font, ch), expected, "U+{value:04X}");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 65536 - 2048);
}

#[test]
fn every_bitmap_glyph_has_the_advance_of_the_game() {
    let config = &dump().unwrap().configs[0];
    for (index, rows) in &config.bitmap_advances {
        let Some(Class::Bitmap(ordinal)) = expected_class(config, *index) else {
            panic!("provider {index} is not a bitmap")
        };
        let font = font_of_one_provider("include/default", "bitmap", ordinal).unwrap();
        for item in rows.iter().flat_map(|row| row.split_whitespace()) {
            let (cp, advance) = item.split_once(':').unwrap();
            let ch = code_point(cp).unwrap();
            assert_eq!(
                font.glyph(ch).advance,
                advance.parse::<f32>().unwrap(),
                "provider {index}, {cp}"
            );
        }
    }
}

#[test]
fn the_unifont_archive_has_the_glyph_widths_of_the_game() {
    let font = font_of_one_provider("include/unifont", "unihex", 1).unwrap();
    let mut counts: BTreeMap<i32, (usize, u32)> = BTreeMap::new();
    let mut archive = 0;
    for ch in (0..=char::MAX as u32).filter_map(char::from_u32) {
        let Some(ImageSource::Unifont { columns, .. }) = font.glyph(ch).image.map(|i| i.source)
        else {
            continue;
        };
        archive += 1;
        let slot = counts.entry(columns as i32).or_insert((0, u32::from(ch)));
        slot.0 += 1;
    }
    assert_eq!(archive, 114_432);
    let dumped: Vec<_> = dump().unwrap().configs[0].unihex_widths[0]
        .widths
        .iter()
        .map(|w| {
            (
                w.pixel_width,
                (w.count, u32::from(code_point(&w.first).unwrap())),
            )
        })
        .collect();
    assert_eq!(counts.into_iter().collect::<Vec<_>>(), dumped);
}

#[test]
fn texts_measure_like_the_game() {
    let font = font_of(0).unwrap();
    for measured in &dump().unwrap().configs[0].strings {
        let text = text_of(&measured.text).unwrap();
        let spans: Vec<Span> = match measured.style.as_str() {
            "plain" => vec![Span::new(text.as_str(), 0)],
            "bold" => vec![Span::new(text.as_str(), 0).bold()],
            "mixed" => measured
                .runs
                .iter()
                .map(|run| {
                    let span = Span::new(text_of(&run.text).unwrap(), 0);
                    if run.bold { span.bold() } else { span }
                })
                .collect(),
            other => panic!("{other}"),
        };
        let name = format!("{} {:?}", measured.style, text);
        if measured.style == "plain" {
            assert_eq!(font.exact_str_width(&text), measured.sum, "{name}");
            assert_eq!(Some(font.str_width(&text)), measured.string_width, "{name}");
        } else {
            assert_eq!(font.exact_width(&spans), measured.sum, "{name}");
            assert_eq!(font.width(&spans), measured.width, "{name}");
        }
    }
}

#[test]
fn cyrillic_greek_accented_latin_and_cjk_have_pictures() {
    let font = font_of(0).unwrap();
    let missing = |ch: char| {
        matches!(
            font.glyph(ch).image.map(|i| i.source),
            Some(ImageSource::Missing)
        )
    };
    for ch in ('\u{0400}'..='\u{045F}').chain("ЁёЇїЄєІіҐґÉéÜßαΩ日本語한あアＡ😀".chars())
    {
        assert!(!missing(ch), "{ch:?}");
    }
    for ch in ['\u{E000}', '\u{FFFE}', '\u{F0000}'] {
        assert!(missing(ch), "{ch:?}");
    }
}
