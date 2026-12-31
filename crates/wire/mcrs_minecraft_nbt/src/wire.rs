use std::io::Cursor;

use mcrs_minecraft_wire::{Error, ErrorKind, Result};

use crate::nbt_read_helper::NbtReadHelper;
use crate::nbt_tag::{NbtTag, skip_run};

pub fn split_wire<'a>(r: &mut &'a [u8]) -> Result<&'a [u8]> {
    split_wire_below(r, 0)
}

pub fn split_wire_below<'a>(r: &mut &'a [u8], level: u32) -> Result<&'a [u8]> {
    let Some(&tag_id) = r.first() else {
        return Err(ErrorKind::UnexpectedEnd.into());
    };
    if tag_id == crate::END_ID {
        return Err(Error::invalid("a network NBT tag must not be TAG_End"));
    }
    let input = *r;
    let mut reader = NbtReadHelper::new(Cursor::new(input)).below_level(level);
    reader.read_root_kind()?;
    NbtTag::walk_data(&mut reader, tag_id, &mut skip_run)?;
    let end = usize::try_from(reader.reader.position())
        .map_err(|_| Error::from(ErrorKind::UnexpectedEnd))?;
    let (tag, rest) = input
        .split_at_checked(end)
        .ok_or(ErrorKind::UnexpectedEnd)?;
    *r = rest;
    Ok(tag)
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
