use serde::de;
use serde::{Deserialize, Deserializer};

pub fn at_most<'de, D, L, T, const MAX: usize>(deserializer: D) -> Result<L, D::Error>
where
    D: Deserializer<'de>,
    L: Deserialize<'de> + AsRef<[T]>,
{
    let list = L::deserialize(deserializer)?;
    let len = list.as_ref().len();
    if len <= MAX {
        Ok(list)
    } else {
        Err(de::Error::invalid_length(len, &"fewer values"))
    }
}
