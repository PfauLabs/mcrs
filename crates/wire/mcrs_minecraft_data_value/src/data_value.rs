use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::de;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::data_value_ref::DataValueRef;
use crate::node::{Format, Node};

#[derive(Debug, Clone, PartialEq)]
pub struct DataValue(pub(crate) Node);

impl DataValue {
    #[must_use]
    pub fn as_ref(&self) -> DataValueRef<'_> {
        DataValueRef::new(&self.0)
    }

    pub fn insert(&mut self, key: &str, text: &str) {
        self.0.insert(key, text);
    }

    pub(crate) fn remove(&mut self, key: &str) {
        self.0.take(key);
    }

    pub fn read<'de, T: Deserialize<'de>, E: de::Error>(self) -> Result<T, E> {
        self.as_ref().read()
    }
}

impl<'de> Deserialize<'de> for DataValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let format = Format::of(&deserializer);
        Node::hold(deserializer, format).map(Self)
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
