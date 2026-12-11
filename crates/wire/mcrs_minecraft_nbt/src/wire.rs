use std::io::{Cursor, Seek, SeekFrom, Write};

use mcrs_minecraft_wire::{Decode, Encode, Error, ErrorKind, Result};

use crate::nbt_read_helper::NbtReadHelper;
use crate::nbt_tag::{FixedRun, NbtCompound, NbtTag};
use crate::write_adaptor::WriteAdaptor;

pub fn rest_after(r: &[u8], position: u64) -> Result<&[u8]> {
    usize::try_from(position)
        .ok()
        .and_then(|position| r.get(position..))
        .ok_or_else(|| ErrorKind::UnexpectedEnd.into())
}

impl Encode for NbtCompound {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        let mut writer = WriteAdaptor::new(&mut w);
        writer.write_u8(crate::COMPOUND_ID).map_err(Error::other)?;
        self.serialize_content(&mut writer).map_err(Error::other)
    }
}

impl Decode<'_> for NbtCompound {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let mut cursor = Cursor::new(*r);
        let compound = NbtCompound::deserialize_root(&mut NbtReadHelper::new(&mut cursor))
            .map_err(Error::other)?;
        *r = rest_after(r, cursor.position())?;
        Ok(compound)
    }
}

impl Encode for NbtTag {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.serialize(&mut WriteAdaptor::new(&mut w))
            .map_err(Error::other)
    }
}

impl Decode<'_> for NbtTag {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let mut cursor = Cursor::new(*r);
        let tag =
            NbtTag::deserialize(&mut NbtReadHelper::new(&mut cursor)).map_err(Error::other)?;
        *r = rest_after(r, cursor.position())?;
        Ok(tag)
    }
}

pub fn split_wire<'a>(r: &mut &'a [u8]) -> Result<&'a [u8]> {
    split_wire_below(r, 0)
}

pub fn split_wire_below<'a>(r: &mut &'a [u8], level: u32) -> Result<&'a [u8]> {
    let input = *r;
    let Some(&tag_id) = input.first() else {
        return Err(ErrorKind::UnexpectedEnd.into());
    };
    if tag_id == crate::END_ID {
        return Err(Error::invalid("a network NBT tag must not be TAG_End"));
    }
    let mut cursor = Cursor::new(input);
    let mut reader = NbtReadHelper::new(&mut cursor).below_level(level);
    reader.read_root_kind().map_err(Error::other)?;
    NbtTag::skip_data(&mut reader, tag_id).map_err(Error::other)?;
    let end =
        usize::try_from(cursor.position()).map_err(|_| Error::from(ErrorKind::UnexpectedEnd))?;
    let (tag, rest) = input
        .split_at_checked(end)
        .ok_or(ErrorKind::UnexpectedEnd)?;
    *r = rest;
    Ok(tag)
}

pub fn positive_zero_in_place(tag: &mut [u8]) -> Result<()> {
    let Some(&tag_id) = tag.first() else {
        return Err(ErrorKind::UnexpectedEnd.into());
    };
    crate::without_nbt_budget(|| {
        let mut reader = NbtReadHelper::new(Cursor::new(tag));
        reader.read_root_kind()?;
        NbtTag::walk_data(&mut reader, tag_id, &mut positive_zero_run)
    })
    .map_err(Error::other)
}

fn positive_zero_run(
    reader: &mut NbtReadHelper<Cursor<&mut [u8]>>,
    run: FixedRun,
) -> std::result::Result<(), crate::Error> {
    let zero: &[u8] = match run.kind {
        crate::FLOAT_ID => &[0; 4],
        crate::DOUBLE_ID => &[0; 8],
        _ => return reader.skip_bytes(run.count as i64 * run.size),
    };
    for _ in 0..run.count {
        let negative_zero = if run.kind == crate::FLOAT_ID {
            reader.get_i32()? == i32::MIN
        } else {
            reader.get_i64()? == i64::MIN
        };
        if negative_zero {
            reader
                .reader
                .seek(SeekFrom::Current(-run.size))
                .and_then(|_| reader.reader.write_all(zero))
                .map_err(crate::Error::Incomplete)?;
        }
    }
    Ok(())
}
