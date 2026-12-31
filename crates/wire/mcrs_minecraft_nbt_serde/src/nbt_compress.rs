use std::io::{Cursor, Read, Write};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;
use mcrs_minecraft_nbt::{Budget, COMPOUND_ID, END_ID, EncodedTag, Error, ReadError};

use crate::{from_bytes, to_bytes};

pub fn read_gzip_compound_tag(input: impl Read + std::io::Seek) -> Result<NbtCompound, Error> {
    let bytes = inflate(input)?;
    let (_, root) =
        EncodedTag::read_file(&mut &*bytes, &mut Budget::unlimited()).map_err(read_error)?;
    match root.to_tag().map_err(|_| Error::Cesu8DecodingError)? {
        NbtTag::Compound(compound) => Ok(compound),
        other => Err(Error::NoRootCompound(other.get_type_id())),
    }
}

pub fn write_gzip_compound_tag_to_bytes(compound: &NbtCompound) -> Result<Vec<u8>, Error> {
    let mut file = WriteAdaptor::new(vec![COMPOUND_ID, 0, 0]);
    compound.serialize_content(&mut file)?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&file.into_inner())
        .map_err(Error::Incomplete)?;
    encoder.finish().map_err(Error::Incomplete)
}

pub fn from_gzip_bytes<'a, T: serde::Deserialize<'a>, R: Read>(input: R) -> Result<T, Error> {
    from_bytes(Cursor::new(inflate(input)?))
}

pub fn to_gzip_bytes_vec<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, Error> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    to_bytes(value, &mut encoder)?;
    encoder.finish().map_err(Error::Incomplete)
}

fn inflate(input: impl Read) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    GzDecoder::new(input)
        .read_to_end(&mut bytes)
        .map_err(Error::Incomplete)?;
    Ok(bytes)
}

#[cold]
fn read_error(error: ReadError) -> Error {
    match error {
        ReadError::UnexpectedEnd => Error::Incomplete(std::io::ErrorKind::UnexpectedEof.into()),
        ReadError::UnknownKind(id) => Error::UnknownTagId(id),
        ReadError::EndRoot => Error::NoRootCompound(END_ID),
        ReadError::RootKind(kind) => Error::NoRootCompound(kind.id()),
        ReadError::NegativeLength(length) => Error::NegativeLength(length),
        ReadError::TooDeep => Error::TooDeep,
        ReadError::Budget => Error::QuotaExceeded,
        ReadError::EndList(_) | ReadError::TooLarge => Error::SerdeError(error.to_string()),
    }
}
