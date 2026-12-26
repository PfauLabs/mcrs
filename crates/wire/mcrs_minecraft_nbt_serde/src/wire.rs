use std::io::{Cursor, Write};

use mcrs_minecraft_wire::{Error, ErrorKind, Result};

use mcrs_minecraft_nbt::rest_after;

pub fn encode_wire<T: serde::Serialize>(value: &T, mut w: impl Write) -> Result<()> {
    let mut bytes = Vec::new();
    crate::encode_wire_bytes(value, &mut bytes).map_err(Error::other)?;
    w.write_all(&bytes)?;
    Ok(())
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
