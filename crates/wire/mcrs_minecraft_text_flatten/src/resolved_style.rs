use mcrs_minecraft_codec::ArgbInt;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_text::{ClickEvent, Color, HoverEvent, ObjectInfo, Style, TextTypes};

#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct ResolvedStyle<'a, I: TextTypes> {
    pub color: Option<Color>,
    pub shadow_color: Option<ArgbInt>,
    pub obfuscated: bool,
    pub bold: bool,
    pub strikethrough: bool,
    pub underlined: bool,
    pub italic: bool,
    pub click_event: Option<&'a ClickEvent<I>>,
    pub hover_event: Option<&'a HoverEvent<I>>,
    pub insertion: Option<&'a str>,
    pub font: Option<GlyphFont<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GlyphFont<'a> {
    Named(&'a ResourceLocationBuf),
    Object(&'a ObjectInfo),
}

impl<'a, I: TextTypes> ResolvedStyle<'a, I> {
    #[must_use]
    pub fn resolve(style: &'a Style<I>, parent: Self) -> Self {
        ResolvedStyle {
            color: style.color.or(parent.color),
            shadow_color: style.shadow_color.or(parent.shadow_color),
            obfuscated: style.obfuscated.unwrap_or(parent.obfuscated),
            bold: style.bold.unwrap_or(parent.bold),
            strikethrough: style.strikethrough.unwrap_or(parent.strikethrough),
            underlined: style.underlined.unwrap_or(parent.underlined),
            italic: style.italic.unwrap_or(parent.italic),
            click_event: style.click_event.as_ref().or(parent.click_event),
            hover_event: style.hover_event.as_ref().or(parent.hover_event),
            insertion: style.insertion.as_deref().or(parent.insertion),
            font: style.font.as_ref().map(GlyphFont::Named).or(parent.font),
        }
    }
}

impl<I: TextTypes> Clone for ResolvedStyle<'_, I> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<I: TextTypes> Copy for ResolvedStyle<'_, I> {}

impl<I: TextTypes> Default for ResolvedStyle<'_, I> {
    fn default() -> Self {
        Self {
            color: None,
            shadow_color: None,
            obfuscated: false,
            bold: false,
            strikethrough: false,
            underlined: false,
            italic: false,
            click_event: None,
            hover_event: None,
            insertion: None,
            font: None,
        }
    }
}
