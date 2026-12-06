#![cfg_attr(
    test,
    expect(
        clippy::disallowed_macros,
        clippy::disallowed_types,
        reason = "test input is written as JSON"
    )
)]

mod click_event;
mod discriminator;
mod hover_event;
mod into_text;
mod item_hover;
mod object_info;
mod raw_text;
mod style;
mod tagged_compound;
mod text;
mod text_content;
mod text_types;

pub use click_event::{ClickEvent, is_allowed_chat_character};
pub use hover_event::HoverEvent;
pub use into_text::IntoText;
pub use item_hover::{DialogRef, ItemHover};
pub use object_info::ObjectInfo;
pub use raw_text::RawText;
pub use style::{
    Color, ColorError, DeclaredStyle, GlyphFont, NamedColor, ResolvedStyle, RgbColor, Style,
};
pub use text::{Text, TextNode};
pub use text_content::{
    ContentField, DataSource, ScoreboardValueContent, TextContent, TranslateArg,
};
pub use text_types::{Serde, TextMap, TextSerde, TextTypes, Value};
