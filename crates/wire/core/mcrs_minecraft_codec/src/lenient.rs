use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Lenient<T>(pub T);

impl<'de, T: DeserializeOwned + Default> Deserialize<'de> for Lenient<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let tag = <Option<NbtTag> as Deserialize>::deserialize(d)?;
        Ok(Self(
            tag.and_then(|tag| from_tag(tag).ok()).unwrap_or_default(),
        ))
    }
}
