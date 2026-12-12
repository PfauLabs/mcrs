use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, de};

pub(crate) fn tagged_compound<'de, D: Deserializer<'de>>(
    d: D,
    tag: &str,
) -> Result<(String, NbtCompound), D::Error> {
    let mut compound = NbtCompound::deserialize(d)?;
    let Some(index) = compound.child_tags.iter().position(|(key, _)| key == tag) else {
        return Err(de::Error::missing_field("action"));
    };
    match compound.child_tags.remove(index).1 {
        NbtTag::String(name) => Ok((name, compound)),
        _ => Err(de::Error::custom(format_args!("'{tag}' is not a string"))),
    }
}

pub(crate) fn variant<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    compound: NbtCompound,
) -> Result<T, D::Error> {
    from_tag(NbtTag::Compound(compound)).map_err(de::Error::custom)
}

pub(crate) fn field<T: DeserializeOwned, E: de::Error>(
    fields: &NbtCompound,
    key: &str,
) -> Result<Option<T>, E> {
    fields
        .get(key)
        .map(|tag| from_tag(tag.clone()).map_err(E::custom))
        .transpose()
}

pub(crate) fn required<T: DeserializeOwned, E: de::Error>(
    fields: &NbtCompound,
    key: &'static str,
) -> Result<T, E> {
    field(fields, key)?.ok_or_else(|| E::missing_field(key))
}

pub(crate) fn lenient<T: DeserializeOwned>(fields: &NbtCompound, key: &str) -> Option<T> {
    fields.get(key).and_then(|tag| from_tag(tag.clone()).ok())
}
