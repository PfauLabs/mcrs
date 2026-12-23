use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::UUID_BYTES;
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};

#[derive(Clone, Copy)]
pub(crate) struct Profile<'a> {
    pub(crate) name: Option<&'a str>,
    pub(crate) uuid: Option<[u8; UUID_BYTES]>,
    pub(crate) properties: &'a [u8],
}

pub(crate) fn read_773<'a>(input: &mut &'a [u8]) -> Result<Profile<'a>, TranslateError> {
    let full = bool::decode(input).map_err(|_| MALFORMED)?;
    let (name, uuid) = if full {
        let uuid = <[u8; UUID_BYTES]>::decode(input).map_err(|_| MALFORMED)?;
        let name = <&str>::decode(input).map_err(|_| MALFORMED)?;
        (Some(name), Some(uuid))
    } else {
        let name = Option::<&str>::decode(input).map_err(|_| MALFORMED)?;
        let uuid = Option::<[u8; UUID_BYTES]>::decode(input).map_err(|_| MALFORMED)?;
        (name, uuid)
    };
    let properties = properties(input)?;
    Ok(Profile {
        name,
        uuid,
        properties,
    })
}

pub(crate) fn read_772<'a>(input: &mut &'a [u8]) -> Result<Profile<'a>, TranslateError> {
    let name = Option::<&str>::decode(input).map_err(|_| MALFORMED)?;
    let uuid = Option::<[u8; UUID_BYTES]>::decode(input).map_err(|_| MALFORMED)?;
    let properties = properties(input)?;
    Ok(Profile {
        name,
        uuid,
        properties,
    })
}

fn properties<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], TranslateError> {
    let start = *input;
    let count = VarInt::decode(input).map_err(|_| MALFORMED)?.0;
    for _ in 0..usize::try_from(count).map_err(|_| MALFORMED)? {
        <&str>::decode(input).map_err(|_| MALFORMED)?;
        <&str>::decode(input).map_err(|_| MALFORMED)?;
        Option::<&str>::decode(input).map_err(|_| MALFORMED)?;
    }
    let len = start
        .len()
        .checked_sub(input.len())
        .ok_or(TranslateError::Internal)?;
    start.get(..len).ok_or(TranslateError::Internal)
}
