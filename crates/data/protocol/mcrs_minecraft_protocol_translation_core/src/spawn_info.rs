use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;

use crate::translate_error::{MALFORMED, TranslateError};

const ENTITY_BYTES: usize = 5;
const LIMITS: usize = 3;
const FLAGS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnInfo<'a> {
    pub dimension_type: i32,
    pub level: &'a str,
}

impl<'a> SpawnInfo<'a> {
    pub fn read(input: &mut &'a [u8]) -> Result<Self, TranslateError> {
        Ok(Self {
            dimension_type: VarInt::decode(input).map_err(|_| MALFORMED)?.0,
            level: <&str>::decode(input).map_err(|_| MALFORMED)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoginParts<'a> {
    pub head: &'a [u8],
    pub spawn_info: &'a [u8],
}

pub fn split_login(body: &[u8]) -> Result<LoginParts<'_>, TranslateError> {
    let mut input = body.get(ENTITY_BYTES..).ok_or(MALFORMED)?;
    for _ in 0..VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0 {
        <&[u8]>::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    for _ in 0..LIMITS {
        VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    let spawn_info = input.get(FLAGS..).ok_or(MALFORMED)?;
    let head = body.len().checked_sub(spawn_info.len()).ok_or(MALFORMED)?;
    let (head, spawn_info) = body.split_at_checked(head).ok_or(MALFORMED)?;
    Ok(LoginParts { head, spawn_info })
}
