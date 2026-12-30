use std::io::Write;

use serde::Serialize;

use crate::tag_serializer::to_nbt_tag;
use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;

pub type Result<T> = std::result::Result<T, Error>;

pub fn to_bytes<T: Serialize>(value: &T, w: impl Write) -> Result<()> {
    let tag = to_nbt_tag(value)?;
    match tag {
        NbtTag::End => return Err(Error::EndRoot),
        NbtTag::Compound(_) => {}
        _ => return Err(Error::NoRootCompound(tag.get_type_id())),
    }
    let mut w = WriteAdaptor::new(w);
    w.write_u8(tag.get_type_id())?;
    w.write_string("")?;
    tag.serialize_data(&mut w)
}
