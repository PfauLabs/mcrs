use crate::field_name;
use mcrs_minecraft_dispatch::{Buffered, BufferedFields};
use serde::{Deserialize, Deserializer, de};

pub(crate) fn tagged_compound<'de, D: Deserializer<'de>>(
    d: D,
    tag: &str,
) -> Result<(String, BufferedFields), D::Error> {
    let mut fields = BufferedFields::deserialize(d)?;
    match fields.take(tag) {
        Some(Buffered::Str(name)) => Ok((name, fields)),
        Some(_) => Err(de::Error::custom(format_args!("'{tag}' is not a string"))),
        None => Err(de::Error::missing_field(field_name::ACTION)),
    }
}

pub(crate) fn variant<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    fields: BufferedFields,
) -> Result<T, D::Error> {
    T::deserialize(fields.into_deserializer())
}
