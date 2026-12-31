use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_wire::Sink;
use serde::Serialize;

use crate::error::tree_error;
use crate::serializer::{write_file, write_network};

pub fn encode_wire<T: Serialize>(
    value: &T,
    out: &mut impl Sink,
) -> mcrs_minecraft_wire::Result<()> {
    let mut bytes = Vec::new();
    write_network(value, &mut bytes)?;
    out.put(&bytes);
    Ok(())
}

pub fn write_gzip_compound_tag_to_bytes(compound: &NbtCompound) -> Result<Vec<u8>, Error> {
    let mut file = Vec::new();
    compound
        .write_file(&mut file, "")
        .map_err(|error| tree_error(error.into()))?;
    gzip(&file)
}

pub fn to_gzip_bytes_vec<T: Serialize>(value: &T) -> Result<Vec<u8>, Error> {
    let mut file = Vec::new();
    write_file(value, &mut file).map_err(tree_error)?;
    gzip(&file)
}

fn gzip(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).map_err(Error::Incomplete)?;
    encoder.finish().map_err(Error::Incomplete)
}
