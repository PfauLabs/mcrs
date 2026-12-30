use mcrs_minecraft_data_value::{DataKind, Held, ReadHeld, data_value, read_held};
use mcrs_minecraft_resource::{RegistryValue, ResourceKey, ResourceLocationBuf};
use serde::de::{Error as _, SeqAccess};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[data_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Either<L, R> {
    Left(L),
    Right(R),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Holder<T> {
    Reference(ResourceLocationBuf),
    Inline(Box<T>),
}

impl<V: RegistryValue> From<ResourceKey<'static, V::Registry>> for Holder<V> {
    fn from(key: ResourceKey<'static, V::Registry>) -> Self {
        Holder::Reference(key.location().into())
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Holder<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_held(deserializer)
    }
}

impl<'de, T: Deserialize<'de>> ReadHeld<'de> for Holder<T> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        match held.kind() {
            DataKind::String => ResourceLocationBuf::read(&held.read::<String>()?)
                .map(Holder::Reference)
                .map_err(A::Error::custom),
            DataKind::Map => held.read().map(Holder::Inline),
            _ => Err(A::Error::custom(
                "expected a registry id or an inline entry",
            )),
        }
    }
}

impl<T: Serialize> Serialize for Holder<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Holder::Reference(id) => id.serialize(serializer),
            Holder::Inline(entry) => entry.serialize(serializer),
        }
    }
}
