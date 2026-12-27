use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_text::{RawText, Text, TextSerde};
use mcrs_minecraft_wire::Result;

pub fn raw_text<I: TextSerde>(text: &Text<I>) -> Result<RawText<'static>> {
    Ok(write_text(text, &NoNames, &mut Vec::new())?.into_owned())
}
