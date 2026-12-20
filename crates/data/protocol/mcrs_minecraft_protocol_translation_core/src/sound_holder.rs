use std::io::Write;

use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;

use crate::data::SOURCE_ONLY_SOUNDS;
use crate::remap::Remap;
use crate::schema::Schema;
use crate::translate_error::TranslateError;

const INTENTIONALLY_EMPTY: &str = "minecraft:intentionally_empty";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundHolder {
    Id(i32),
    Direct(&'static str),
}

impl Encode for SoundHolder {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_protocol::wire::Result<()> {
        match self {
            Self::Id(holder) => VarInt(*holder).encode(w),
            Self::Direct(key) => {
                VarInt(0).encode(&mut w)?;
                key.encode(&mut w)?;
                false.encode(w)
            }
        }
    }
}

#[must_use]
pub fn source_only_sound(target: i32, key: &str) -> bool {
    let Some(from) = Schema::of(target).and_then(|schema| schema.index().checked_add(1)) else {
        return false;
    };
    SOURCE_ONLY_SOUNDS
        .iter()
        .any(|sound| sound.from == from && sound.key == key)
}

pub fn sound_holder(remap: &Remap, id: u32) -> Result<SoundHolder, TranslateError> {
    if let Some(target) = remap.get(id) {
        return target
            .checked_add(1)
            .and_then(|holder| i32::try_from(holder).ok())
            .map(SoundHolder::Id)
            .ok_or(TranslateError::Internal);
    }
    let key = if remap.from() > remap.to() {
        remap.from().source_only_sound(id)
    } else {
        older_only_sound(remap, id)
    };
    key.map(SoundHolder::Direct)
        .ok_or(TranslateError::MissingMapping {
            domain: remap.domain(),
            id,
        })
}

fn older_only_sound(remap: &Remap, id: u32) -> Option<&'static str> {
    let empty = remap.from().empty_sound();
    (empty == Some(id)).then_some(INTENTIONALLY_EMPTY)
}
