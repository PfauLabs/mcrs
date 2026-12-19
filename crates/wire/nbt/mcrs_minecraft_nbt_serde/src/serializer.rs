use std::io::Write;

use serde::Serialize;

use crate::tag_serializer::to_nbt_tag;
use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;

pub type Result<T> = std::result::Result<T, Error>;

fn write_root<T: Serialize>(value: &T, name: Option<&str>, w: impl Write) -> Result<()> {
    let tag = to_nbt_tag(value)?;
    match tag {
        NbtTag::End => return Err(Error::EndRoot),
        NbtTag::Compound(_) => {}
        _ if name.is_some() => return Err(Error::NoRootCompound(tag.get_type_id())),
        _ => {}
    }
    let mut w = WriteAdaptor::new(w);
    w.write_u8(tag.get_type_id())?;
    if let Some(name) = name {
        w.write_string(name)?;
    }
    tag.serialize_data(&mut w)
}

pub fn to_bytes_unnamed<T: Serialize>(value: &T, w: impl Write) -> Result<()> {
    write_root(value, None, w)
}

pub fn to_bytes<T: Serialize>(value: &T, w: impl Write) -> Result<()> {
    write_root(value, Some(""), w)
}
