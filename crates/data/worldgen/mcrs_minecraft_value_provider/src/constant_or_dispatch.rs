use mcrs_minecraft_data_value::{DataKind, Held, ReadHeld, read_held};
use serde::de::{Error as _, SeqAccess};
use serde::{Deserialize, Deserializer};

pub(crate) enum ConstantOrDispatch<V, D> {
    Bare(V),
    Dispatched(D),
}

impl<'de, V: Deserialize<'de>, D: Deserialize<'de>> Deserialize<'de> for ConstantOrDispatch<V, D> {
    fn deserialize<De: Deserializer<'de>>(deserializer: De) -> Result<Self, De::Error> {
        read_held(deserializer)
    }
}

impl<'de, V: Deserialize<'de>, D: Deserialize<'de>> ReadHeld<'de> for ConstantOrDispatch<V, D> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        match held.kind() {
            DataKind::Map if held.has_key("type")? => held.read().map(Self::Dispatched),
            DataKind::Map | DataKind::Number => held.read().map(Self::Bare),
            _ => Err(A::Error::custom("expected a constant or a typed provider")),
        }
    }
}
