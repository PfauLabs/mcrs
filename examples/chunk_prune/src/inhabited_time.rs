use std::io::Read;

use mcrs_minecraft_nbt::{
    Budget, COMPOUND_ID, END_ID, EncodedTag, Kind, LONG_ID, ReadError, StrRef,
};
use mcrs_minecraft_nbt_serde::DEFAULT_INFLATE_LIMIT;

const KEY: &[u8] = b"InhabitedTime";
const FIRST_PREFIX: usize = 64 * 1024;

pub fn read(mut record: impl Read, nbt: &mut Vec<u8>) -> Option<i64> {
    nbt.clear();
    let mut prefix = FIRST_PREFIX;
    let mut resume = None;
    loop {
        let wanted = prefix.saturating_sub(nbt.len());
        nbt.reserve(wanted);
        let read = record.by_ref().take(wanted as u64).read_to_end(nbt).ok()?;
        match walk(nbt, &mut resume) {
            Ok(time) => return time,
            Err(ReadError::UnexpectedEnd) if read == wanted && prefix < DEFAULT_INFLATE_LIMIT => {
                prefix = prefix.saturating_mul(2).min(DEFAULT_INFLATE_LIMIT);
            }
            Err(_) => return None,
        }
    }
}

fn walk(nbt: &[u8], resume: &mut Option<usize>) -> Result<Option<i64>, ReadError> {
    let mut rest = if let Some(entry) = *resume {
        nbt.get(entry..).ok_or(ReadError::UnexpectedEnd)?
    } else {
        let (&kind, mut rest) = nbt.split_first().ok_or(ReadError::UnexpectedEnd)?;
        if kind != COMPOUND_ID {
            return Ok(None);
        }
        StrRef::read(&mut rest)?;
        rest
    };
    loop {
        *resume = Some(nbt.len() - rest.len());
        let (&id, after) = rest.split_first().ok_or(ReadError::UnexpectedEnd)?;
        rest = after;
        if id == END_ID {
            return Ok(None);
        }
        if StrRef::read(&mut rest)?.as_bytes() == KEY {
            if id != LONG_ID {
                return Ok(None);
            }
            let time = rest.first_chunk().ok_or(ReadError::UnexpectedEnd)?;
            return Ok(Some(i64::from_be_bytes(*time)));
        }
        let kind = Kind::from_id(id).ok_or(ReadError::UnknownKind(id))?;
        EncodedTag::read_payload(&mut rest, kind, 1, &mut Budget::unlimited())?;
    }
}
