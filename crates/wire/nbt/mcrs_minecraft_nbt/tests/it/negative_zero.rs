use std::io::Cursor;

use mcrs_minecraft_nbt::Nbt;
use mcrs_minecraft_nbt::nbt_read_helper::NbtReadHelper;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

fn read(bytes: &[u8]) -> Nbt {
    let mut reader = NbtReadHelper::new(Cursor::new(bytes.to_vec()));
    Nbt::read_unnamed(&mut reader).expect("fixture bytes are valid network NBT")
}

#[test]
fn network_float_and_double_negative_zero_read_as_positive_zero() {
    let nbt = read(&[
        0x0a, 0x05, 0x00, 0x01, b'f', 0x80, 0x00, 0x00, 0x00, 0x06, 0x00, 0x01, b'd', 0x80, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]);
    assert!(
        matches!(nbt.root_tag.get("f"), Some(NbtTag::Float(v)) if v.to_bits() == 0),
        "float"
    );
    assert!(
        matches!(nbt.root_tag.get("d"), Some(NbtTag::Double(v)) if v.to_bits() == 0),
        "double"
    );
}

#[test]
fn network_nan_and_infinity_keep_their_bits() {
    let nbt = read(&[
        0x0a, 0x05, 0x00, 0x01, b'f', 0xff, 0xa0, 0x00, 0x01, 0x06, 0x00, 0x01, b'd', 0xff, 0xf0,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]);
    assert!(matches!(nbt.root_tag.get("f"), Some(NbtTag::Float(v)) if v.to_bits() == 0xffa0_0001));
    assert!(
        matches!(nbt.root_tag.get("d"), Some(NbtTag::Double(v)) if v.is_infinite() && v.is_sign_negative())
    );
}

#[test]
fn building_a_tag_in_code_drops_the_sign_of_zero() {
    assert!(matches!(NbtTag::from(-0.0f32), NbtTag::Float(v) if v.to_bits() == 0));
    assert!(matches!(NbtTag::double(-0.0), NbtTag::Double(v) if v.to_bits() == 0));
}
