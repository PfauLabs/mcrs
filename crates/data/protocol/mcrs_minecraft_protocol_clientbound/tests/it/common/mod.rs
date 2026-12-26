use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_registry_fixtures::sorted;
use mcrs_minecraft_text::{RawText, Text, TextSerde};

pub fn encoded(value: &impl mcrs_minecraft_protocol::Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

pub fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

pub fn nbt_tree(bytes: &[u8]) -> NbtTag {
    sorted(mcrs_minecraft_nbt_serde::from_bytes_unnamed(&mut std::io::Cursor::new(bytes)).unwrap())
}

pub fn raw_text<I: TextSerde>(text: &Text<I>) -> RawText<'static> {
    let mut scratch = Vec::new();
    write_text(text, &NoNames, &mut scratch)
        .expect("the text encodes")
        .into_owned()
}
