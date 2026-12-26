use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_registry_fixtures::sorted;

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
