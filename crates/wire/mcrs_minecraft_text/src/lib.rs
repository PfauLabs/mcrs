#![cfg_attr(
    test,
    expect(
        clippy::disallowed_macros,
        clippy::disallowed_types,
        reason = "test input is written as JSON"
    )
)]

mod click_event;
mod color;
mod data_source;
mod discriminator;
mod into_text;
mod item_hover;
mod object_info;
mod raw_text;
mod tagged_compound;
mod text;
mod text_types;
mod uuid_form;

pub use click_event::{ClickEvent, is_allowed_chat_character};
pub use color::{Color, ColorError, NamedColor, RgbColor};
pub use data_source::{DataSource, ScoreboardValueContent};
pub use into_text::IntoText;
pub use item_hover::{DialogRef, ItemHover};
pub use object_info::ObjectInfo;
pub use raw_text::RawText;
pub use text::{HoverEvent, Style, Text, TextContent, TextNode, TranslateArg};
pub use text_types::{Serde, TextMap, TextSerde, TextTypes, Value};
