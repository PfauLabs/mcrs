use serde::de::{Error, Unexpected};

use crate::optional_flag;

pub fn nbt_flag<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    optional_flag(deserializer)?.ok_or_else(|| {
        D::Error::invalid_type(Unexpected::Unit, &"a boolean or the byte NBT stores one as")
    })
}
