use core::error::Error;
use core::fmt;

use bevy_math::IVec2;

use crate::event_index::EventIndex;
use crate::font_definition::{BitmapPage, FontOptions, Kind, Loading, Source};
use crate::font_error::FontError;
use crate::font_glyph::{
    AtlasObject, Glyph, GlyphStyle, ImageSource, MISSING, Slant, Weight, object_advance,
};
use crate::font_notice::FontNotice;
use crate::font_unihex::{CELL_BYTES, InflatedFile};
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_resource_pack::PackFiles;
use mcrs_minecraft_text::FormatCode;

pub(crate) const DEFAULT_FONT: ResourceLocation<'static> = rl!("minecraft:default");

#[derive(Clone, Debug)]
pub struct LoadedFont {
    pub font: Font,
    pub notices: Vec<FontNotice>,
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
#[derive(Clone, Debug, Default)]
pub struct Font {
    sources: Vec<Source>,
    options: FontOptions,
}

impl Font {
    pub fn load<E: fmt::Display>(
        pack: &PackFiles,
        options: FontOptions,
        inflate: impl Fn(&[u8]) -> Result<Vec<InflatedFile>, E>,
    ) -> Result<LoadedFont, FontLoadFailure> {
        let mut loading = Loading::new(pack, inflate);
        match loading.sources(DEFAULT_FONT) {
            Ok(sources) => Ok(LoadedFont {
                font: Self { sources, options },
                notices: loading.into_notices(),
            }),
            Err(error) => Err(FontLoadFailure {
                error,
                notices: loading.into_notices(),
            }),
        }
    }

    fn active(&self) -> impl Iterator<Item = (usize, &Source)> {
        self.sources
            .iter()
            .enumerate()
            .filter(|(_, source)| source.filter.passes(self.options))
    }

    pub fn bitmap_pages(&self) -> impl Iterator<Item = (usize, &BitmapPage)> {
        self.sources
            .iter()
            .enumerate()
            .filter_map(|(index, source)| match &source.kind {
                Kind::Bitmap(page) => Some((index, page)),
                Kind::Space(_) | Kind::Unihex(_) => None,
            })
    }

    pub fn glyph(&self, ch: char) -> Glyph {
        self.active()
            .find_map(|(index, source)| match &source.kind {
                Kind::Space(advances) => advances.get(&ch).map(|&advance| Glyph {
                    advance,
                    offset: 1.0,
                    image: None,
                }),
                Kind::Bitmap(page) => page.glyph(index, ch),
                Kind::Unihex(hex) => hex.glyph(index, ch),
            })
            .unwrap_or(MISSING)
    }

    pub fn unifont_cell(&self, ch: char) -> Option<[u8; CELL_BYTES]> {
        let ImageSource::Unifont { source, .. } = self.glyph(ch).image?.source else {
            return None;
        };
        let Kind::Unihex(hex) = &self.sources.get(source)?.kind else {
            return None;
        };
        let mut cell = [0; CELL_BYTES];
        hex.rasterise(ch, &mut cell).then_some(cell)
    }

    pub fn advance(&self, ch: char, weight: Weight) -> f32 {
        let glyph = self.glyph(ch);
        glyph.advance
            + match weight {
                Weight::Regular => 0.0,
                Weight::Bold => glyph.offset,
            }
    }

    pub(crate) fn span_advance(&self, span: &Span, ch: char) -> f32 {
        match &span.object {
            Some(object) if object.is_known_atlas() => object_advance(span.style.weight),
            Some(_) => {
                MISSING.advance
                    + match span.style.weight {
                        Weight::Regular => 0.0,
                        Weight::Bold => MISSING.offset,
                    }
            }
            None => self.advance(ch, span.style.weight),
        }
    }

    pub fn exact_width(&self, spans: &[Span]) -> f32 {
        spans
            .iter()
            .flat_map(|span| span.text.chars().map(|ch| self.span_advance(span, ch)))
            .sum()
    }

    pub fn width(&self, spans: &[Span]) -> i32 {
        self.exact_width(spans).ceil() as i32
    }

    pub fn exact_str_width(&self, text: &str) -> f32 {
        styled(text, GlyphStyle::default())
            .map(|(ch, style)| self.advance(ch, style.weight))
            .sum()
    }

    pub fn str_width(&self, text: &str) -> i32 {
        self.exact_str_width(text).ceil() as i32
    }
}

pub fn styled(text: &str, base: GlyphStyle) -> impl Iterator<Item = (char, GlyphStyle)> + '_ {
    let mut style = base;
    let mut chars = text.chars().peekable();
    std::iter::from_fn(move || {
        loop {
            let ch = chars.next()?;
            if ch == '§'
                && let Some(code) = chars.peek().copied().and_then(FormatCode::from_char)
            {
                chars.next();
                match code {
                    FormatCode::Bold => style.weight = Weight::Bold,
                    FormatCode::Italic => style.slant = Slant::Italic,
                    FormatCode::Color(_) => style = GlyphStyle::default(),
                    FormatCode::Reset => style = base,
                    FormatCode::Obfuscated | FormatCode::Strikethrough | FormatCode::Underlined => {
                    }
                }
                continue;
            }
            return Some((ch, style));
        }
    })
}

pub type ClickEvent = mcrs_minecraft_text::ClickEvent<
    mcrs_minecraft_item::ItemValue<mcrs_minecraft_registries::Named>,
>;

pub type Hover = mcrs_minecraft_text::HoverEvent<
    mcrs_minecraft_item::ItemValue<mcrs_minecraft_registries::Named>,
>;

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub color: u32,
    pub shadow_color: Option<u32>,
    pub style: GlyphStyle,
    pub object: Option<AtlasObject>,
    pub hover: Option<EventIndex>,
    pub click: Option<EventIndex>,
    pub insertion: Option<Box<str>>,
}

impl Span {
    pub fn new(text: impl Into<String>, color: u32) -> Self {
        Self {
            text: text.into(),
            color,
            shadow_color: None,
            style: GlyphStyle::default(),
            object: None,
            hover: None,
            click: None,
            insertion: None,
        }
    }

    pub fn bold(mut self) -> Self {
        self.style.weight = Weight::Bold;
        self
    }

    pub fn italic(mut self) -> Self {
        self.style.slant = Slant::Italic;
        self
    }
}

pub fn span_at<'s>(
    font: &Font,
    origin: IVec2,
    spans: &'s [Span],
    point: IVec2,
) -> Option<&'s Span> {
    if point.y < origin.y || point.y >= origin.y + 9 {
        return None;
    }
    let mut x = origin.x as f32;
    for span in spans {
        for ch in span.text.chars() {
            let right = x + font.span_advance(span, ch);
            if x <= point.x as f32 && (point.x as f32) < right {
                return Some(span);
            }
            x = right;
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontLoadFailure {
    pub error: FontError,
    pub notices: Vec<FontNotice>,
}

impl fmt::Display for FontLoadFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(formatter)
    }
}

impl Error for FontLoadFailure {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styled_tracks_italic_with_bold_colour_and_reset_codes() {
        let style = |weight, slant| GlyphStyle { weight, slant };
        let upright = GlyphStyle::default();
        let italic = style(Weight::Regular, Slant::Italic);
        let cases: [(GlyphStyle, &str, &[(char, GlyphStyle)]); 2] = [
            (
                upright,
                "§oA§lB§nC§cD§OE§rF",
                &[
                    ('A', italic),
                    ('B', style(Weight::Bold, Slant::Italic)),
                    ('C', style(Weight::Bold, Slant::Italic)),
                    ('D', upright),
                    ('E', italic),
                    ('F', upright),
                ],
            ),
            (
                italic,
                "A§lB§cC§rD",
                &[
                    ('A', italic),
                    ('B', style(Weight::Bold, Slant::Italic)),
                    ('C', upright),
                    ('D', italic),
                ],
            ),
        ];
        for (base, text, expected) in cases {
            let parsed: Vec<_> = styled(text, base).collect();
            assert_eq!(parsed, expected, "{text}");
        }
        let font = Font::default();
        assert_eq!(
            font.exact_str_width("§oHello"),
            font.exact_str_width("Hello")
        );
    }
}
