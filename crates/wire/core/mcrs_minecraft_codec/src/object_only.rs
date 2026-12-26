use mcrs_minecraft_data_value::{DataKind, Held, ReadHeld, read_held};
use serde::de::{Error as _, SeqAccess};
use serde::{Deserialize, Deserializer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ObjectOnly<T>(pub T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for ObjectOnly<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        read_held(d)
    }
}

impl<'de, T: Deserialize<'de>> ReadHeld<'de> for ObjectOnly<T> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        if held.kind() != DataKind::Map {
            return Err(A::Error::custom("expected an object"));
        }
        held.read().map(ObjectOnly)
    }
}
