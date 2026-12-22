use glam::DVec3;
use mcrs_minecraft_protocol::{Decode, VarInt};
use uuid::Uuid;

use crate::translate_error::{MALFORMED, TranslateError};

pub const UUID_BYTES: usize = size_of::<Uuid>();
pub const POSITION_BYTES: usize = size_of::<DVec3>();
pub const KNOCKBACK_BYTES: usize = size_of::<DVec3>();
pub const EXPLOSION_CENTER_BYTES: usize = size_of::<DVec3>();
pub const EXPLOSION_SIZE_BYTES: usize = size_of::<f32>() + size_of::<i32>();
pub const EXPLOSION_HEAD_BYTES: usize = EXPLOSION_CENTER_BYTES + EXPLOSION_SIZE_BYTES;
pub const TELEPORT_MOTION_BYTES: usize = 2 * size_of::<DVec3>();

pub struct EntityHead<'a> {
    pub entity: i32,
    pub kind: u32,
    pub rest: &'a [u8],
}

impl<'a> EntityHead<'a> {
    pub fn read(body: &'a [u8]) -> Result<Self, TranslateError> {
        let mut input = body;
        let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        input = input.get(UUID_BYTES..).ok_or(MALFORMED)?;
        let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        Ok(Self {
            entity,
            kind: u32::try_from(kind).map_err(|_| MALFORMED)?,
            rest: input,
        })
    }
}

pub fn removed_entities(body: &[u8]) -> Result<impl Iterator<Item = i32> + '_, TranslateError> {
    let mut input = body;
    let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let count = usize::try_from(count).map_err(|_| MALFORMED)?;
    let mut entities = input;
    for _ in 0..count {
        VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    Ok((0..count).filter_map(move |_| VarInt::decode(&mut entities).ok().map(|entity| entity.0)))
}
