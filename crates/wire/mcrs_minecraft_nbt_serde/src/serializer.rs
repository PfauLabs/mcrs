use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use serde::Serialize;

use crate::tag_serializer::to_nbt_tag;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;
use mcrs_minecraft_nbt::{COMPOUND_ID, Error};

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

pub fn write_gzip_compound_tag_to_bytes(compound: &NbtCompound) -> Result<Vec<u8>> {
    let mut file = WriteAdaptor::new(vec![COMPOUND_ID, 0, 0]);
    compound.serialize_content(&mut file)?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&file.into_inner())
        .map_err(Error::Incomplete)?;
    encoder.finish().map_err(Error::Incomplete)
}

pub fn to_gzip_bytes_vec<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    to_bytes(value, &mut encoder)?;
    encoder.finish().map_err(Error::Incomplete)
}
