use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::de::{self, IntoDeserializer};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::data_value_deserializer::DataValueDeserializer;
use crate::data_value_ref::DataValueRef;
use crate::node::Node;
use crate::reader::Reader;

#[derive(Debug, Clone, PartialEq)]
pub struct DataValue(pub(crate) Node);

impl DataValue {
    #[must_use]
    pub fn as_ref(&self) -> DataValueRef<'_> {
        DataValueRef::new(&self.0)
    }

    pub fn read<'de, T: Deserialize<'de>, E: de::Error>(self) -> Result<T, E> {
        T::deserialize(Reader(self.0)).map_err(E::custom)
    }
}

impl<'de> Deserialize<'de> for DataValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Node::hold(deserializer).map(Self)
    }
}

impl Serialize for DataValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl From<NbtTag> for DataValue {
    fn from(tag: NbtTag) -> Self {
        Self(Node::Nbt(tag))
    }
}

impl<'de, E: de::Error> IntoDeserializer<'de, E> for DataValue {
    type Deserializer = DataValueDeserializer<E>;

    fn into_deserializer(self) -> DataValueDeserializer<E> {
        DataValueDeserializer::new(Reader(self.0))
    }
}
