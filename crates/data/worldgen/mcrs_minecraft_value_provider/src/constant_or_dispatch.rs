use mcrs_minecraft_data_value::{DataKind, DataValue};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

pub(crate) enum ConstantOrDispatch<V, D> {
    Bare(V),
    Dispatched(D),
}

impl<'de, V: Deserialize<'de>, D: Deserialize<'de>> ConstantOrDispatch<V, D> {
    pub(crate) fn deserialize<De: Deserializer<'de>>(deserializer: De) -> Result<Self, De::Error> {
        let value = DataValue::deserialize(deserializer)?;
        match value.as_ref().kind() {
            DataKind::Map
                if value
                    .as_ref()
                    .entries()
                    .is_some_and(|mut entries| entries.any(|(key, _)| key == "type")) =>
            {
                value.read().map(Self::Dispatched)
            }
            DataKind::Map | DataKind::Number => value.read().map(Self::Bare),
            _ => Err(De::Error::custom("expected a constant or a typed provider")),
        }
    }
}
