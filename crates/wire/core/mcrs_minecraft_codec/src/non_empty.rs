use serde::Deserialize;
use serde::Deserializer;
use serde::de::Error as _;

pub fn non_empty<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let values = Vec::<T>::deserialize(deserializer)?;
    if values.is_empty() {
        return Err(D::Error::custom("List must have contents"));
    }
    Ok(values)
}
