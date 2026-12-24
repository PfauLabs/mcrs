use mcrs_minecraft_data_value::{DataKind, DataValue};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ObjectOnly<T>(pub T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for ObjectOnly<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = DataValue::deserialize(d)?;
        if value.as_ref().kind() != DataKind::Map {
            return Err(D::Error::custom("expected an object"));
        }
        value.read().map(ObjectOnly)
    }
}
