use std::io::{self, Cursor, Seek, SeekFrom, Write};

use mcrs_minecraft_wire::{Decode, Encode, Error, ErrorKind, Result, Sink};

use crate::nbt_read_helper::NbtReadHelper;
use crate::nbt_tag::{NbtTag, Step, skip_run};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireString<'a> {
    Key(&'a [u8]),
    Value(&'a [u8]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WireNbt<'a>(pub &'a [u8]);

impl<'a> Decode<'a> for WireNbt<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        split_wire(r).map(Self)
    }
}

impl Encode for WireNbt<'_> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        out.put(self.0);
        Ok(())
    }
}

pub(crate) struct SinkWriter<'a, S>(pub(crate) &'a mut S);

impl<S: Sink> Write for SinkWriter<'_, S> {
    #[inline]
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.put(bytes);
        Ok(bytes.len())
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub fn split_wire<'a>(r: &mut &'a [u8]) -> Result<&'a [u8]> {
    split_wire_below(r, 0)
}

pub fn split_wire_below<'a>(r: &mut &'a [u8], level: u32) -> Result<&'a [u8]> {
    split(r, level, &mut skip_run)
}

pub fn split_wire_strings<'a>(
    r: &mut &'a [u8],
    mut visit: impl FnMut(WireString<'a>),
) -> Result<&'a [u8]> {
    split(r, 0, &mut |reader, step| match step {
        Step::Key(len) => lend(reader, len).map(|key| visit(WireString::Key(key))),
        Step::String(len) => lend(reader, len).map(|value| visit(WireString::Value(value))),
        Step::Run(_) => skip_run(reader, step),
    })
}

pub fn split_wire_payload<'a>(r: &mut &'a [u8], tag_id: u8, level: u32) -> Result<&'a [u8]> {
    split_payload(r, tag_id, level, Root::Payload, &mut skip_run)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Root {
    Tag,
    Payload,
}

fn split<'a, F>(r: &mut &'a [u8], level: u32, step: &mut F) -> Result<&'a [u8]>
where
    F: FnMut(&mut NbtReadHelper<Cursor<&'a [u8]>>, Step) -> std::result::Result<(), crate::Error>,
{
    let Some(&tag_id) = r.first() else {
        return Err(ErrorKind::UnexpectedEnd.into());
    };
    if tag_id == crate::END_ID {
        return Err(Error::invalid("a network NBT tag must not be TAG_End"));
    }
    split_payload(r, tag_id, level, Root::Tag, step)
}

fn split_payload<'a, F>(
    r: &mut &'a [u8],
    tag_id: u8,
    level: u32,
    root: Root,
    step: &mut F,
) -> Result<&'a [u8]>
where
    F: FnMut(&mut NbtReadHelper<Cursor<&'a [u8]>>, Step) -> std::result::Result<(), crate::Error>,
{
    let input = *r;
    let mut reader = NbtReadHelper::new(Cursor::new(input)).below_level(level);
    if root == Root::Tag {
        reader.read_root_kind()?;
    }
    NbtTag::walk_data(&mut reader, tag_id, step)?;
    let end = usize::try_from(reader.reader.position())
        .map_err(|_| Error::from(ErrorKind::UnexpectedEnd))?;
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
    .map_err(Error::from)
}

fn lend<'a>(
    reader: &mut NbtReadHelper<Cursor<&'a [u8]>>,
    len: usize,
) -> std::result::Result<&'a [u8], crate::Error> {
    let input: &'a [u8] = reader.reader.get_ref();
    let bytes = usize::try_from(reader.reader.position())
        .ok()
        .and_then(|start| input.get(start..start.checked_add(len)?))
        .ok_or_else(|| crate::Error::Incomplete(io::ErrorKind::UnexpectedEof.into()))?;
    reader.skip_bytes(len as i64)?;
    Ok(bytes)
}

fn positive_zero_run(
    reader: &mut NbtReadHelper<Cursor<&mut [u8]>>,
    step: Step,
) -> std::result::Result<(), crate::Error> {
    let Step::Run(run) = step else {
        return skip_run(reader, step);
    };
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

impl From<crate::error::ReadError> for mcrs_minecraft_wire::Error {
    #[cold]
    fn from(error: crate::error::ReadError) -> Self {
        use crate::error::ReadError;
        use mcrs_minecraft_wire::ErrorKind;
        match error {
            ReadError::UnexpectedEnd => ErrorKind::UnexpectedEnd,
            ReadError::TooDeep => ErrorKind::TooDeep {
                max: crate::error::MAX_DEPTH,
            },
            ReadError::NegativeLength(length) => ErrorKind::NegativeLength(length),
            ReadError::UnknownKind(tag) => ErrorKind::UnknownTag {
                ty: "NBT kind",
                tag: tag.into(),
            },
            ReadError::EndRoot => ErrorKind::Invalid("a network NBT tag must not be TAG_End"),
            ReadError::RootKind(_) => {
                ErrorKind::Invalid("the root of a file NBT is not a compound")
            }
            ReadError::EndList(_) => ErrorKind::Invalid("a list of TAG_End has a length above 0"),
            ReadError::TooLarge => ErrorKind::Invalid("an NBT list or compound is too large"),
            ReadError::Budget => ErrorKind::Invalid("the NBT exceeds its budget"),
        }
        .into()
    }
}

impl From<crate::error::MalformedString> for mcrs_minecraft_wire::Error {
    #[cold]
    fn from(_: crate::error::MalformedString) -> Self {
        mcrs_minecraft_wire::ErrorKind::InvalidUtf8.into()
    }
}
