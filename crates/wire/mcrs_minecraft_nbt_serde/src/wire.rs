use std::io::{Cursor, Write};

use mcrs_minecraft_wire::{Error, ErrorKind, Result};

use mcrs_minecraft_nbt::rest_after;

pub fn encode_wire<T: serde::Serialize>(value: &T, w: impl Write) -> Result<()> {
    crate::to_bytes_unnamed(value, w).map_err(Error::other)
}

pub type WireDeserializer<'x, 'y> = crate::deserializer::Deserializer<&'x mut Cursor<&'y [u8]>>;

pub fn read_wire<T>(
    r: &mut &[u8],
    read: impl FnOnce(&mut WireDeserializer<'_, '_>) -> Result<T>,
) -> Result<T> {
    match r.first() {
        None => return Err(ErrorKind::UnexpectedEnd.into()),
        Some(&mcrs_minecraft_nbt::END_ID) => {
            return Err(Error::invalid("a network NBT tag must not be TAG_End"));
        }
        Some(_) => {}
    }
    let mut cursor = Cursor::new(*r);
    let mut d = crate::deserializer::Deserializer::new(
        &mut cursor,
        crate::deserializer::RootName::Nameless,
    );
    let value = read(&mut d)?;
    *r = rest_after(r, cursor.position())?;
    Ok(value)
}

pub fn decode_wire<T: serde::de::DeserializeOwned>(r: &mut &[u8]) -> Result<T> {
    read_wire(r, |d| T::deserialize(&mut *d).map_err(Error::other))
}
