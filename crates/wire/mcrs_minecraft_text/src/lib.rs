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
pub mod field_name;
mod format_code;
mod into_text;
mod item_hover;
mod json_text;
mod object_info;
mod raw_text;
mod tagged_compound;
mod text;
mod text_types;

pub use click_event::{ClickEvent, is_allowed_chat_character, is_web_uri};
pub use color::{Color, ColorError, NamedColor, RgbColor};
pub use data_source::{DataSource, ScoreboardValueContent};
pub use format_code::FormatCode;
pub use into_text::IntoText;
pub use item_hover::{DialogRef, ItemHover};
pub use json_text::{json_to_text, text_to_json};
pub use object_info::ObjectInfo;
pub use raw_text::RawText;
pub use text::{
    HoverEvent, Style, Text, TextContent, TextNode, TranslateArg, parse_hyphenated_uuid,
};
pub use text_types::{Serde, TextMap, TextSerde, TextTypes, Value};
