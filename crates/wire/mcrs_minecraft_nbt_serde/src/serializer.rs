use std::io::Write;

use serde::Serialize;

use crate::tag_serializer::to_nbt_tag;
use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::encoding::{BigEndian, NbtEncoding};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;

pub type Result<T> = std::result::Result<T, Error>;

fn write_root<E: NbtEncoding, T: Serialize>(
    value: &T,
    name: Option<String>,
    w: impl Write,
) -> Result<()> {
    let tag = to_nbt_tag(value)?;
    match tag {
        NbtTag::End => return Err(Error::EndRoot),
        NbtTag::Compound(_) => {}
        _ if name.is_some() => return Err(Error::NoRootCompound(tag.get_type_id())),
        _ => {}
    }
    let mut w = WriteAdaptor::<_, E>::with_encoding(w);
    w.write_u8(tag.get_type_id())?;
    if let Some(name) = name {
        E::write_string(&mut w, &name)?;
    }
    tag.serialize_data(&mut w)
}

pub fn to_bytes_unnamed<T: Serialize>(value: &T, w: impl Write) -> Result<()> {
    to_bytes_unnamed_with::<BigEndian, T>(value, w)
}

pub fn to_bytes_unnamed_with<E: NbtEncoding, T: Serialize>(value: &T, w: impl Write) -> Result<()> {
    write_root::<E, T>(value, None, w)
}

pub fn to_bytes_named<T: Serialize>(value: &T, name: String, w: impl Write) -> Result<()> {
    to_bytes_named_with::<BigEndian, T>(value, name, w)
}

pub fn to_bytes_named_with<E: NbtEncoding, T: Serialize>(
    value: &T,
    name: String,
    w: impl Write,
) -> Result<()> {
    write_root::<E, T>(value, Some(name), w)
}

pub fn to_bytes<T: Serialize>(value: &T, w: impl Write) -> Result<()> {
    to_bytes_with::<BigEndian, T>(value, w)
}

pub fn to_bytes_with<E: NbtEncoding, T: Serialize>(value: &T, w: impl Write) -> Result<()> {
    to_bytes_named_with::<E, T>(value, String::new(), w)
}
