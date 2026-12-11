use std::fmt;

use mcrs_minecraft_codec::{Bounded, is_default};
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::de::{Error as _, MapAccess, Visitor, value};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, PartialEq)]
pub struct SavedItem {
    id: ResourceLocationBuf,
    count: Count,
    components: NbtCompound,
}

impl SavedItem {
    pub fn new(
        id: ResourceLocationBuf,
        count: Count,
        components: NbtCompound,
    ) -> Result<Self, SavedItemError> {
        if is_air(id.as_location()) {
            return Err(SavedItemError::AirItem);
        }
        Ok(Self {
            id,
            count,
            components,
        })
    }

    #[must_use]
    pub fn id(&self) -> &ResourceLocationBuf {
        &self.id
    }

    #[must_use]
    pub fn count(&self) -> Count {
        self.count
    }

    #[must_use]
    pub fn components(&self) -> &NbtCompound {
        &self.components
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SavedItemError {
    AirItem,
    CountOutOfRange,
}

impl fmt::Display for SavedItemError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AirItem => formatter.write_str("Item must not be minecraft:air"),
            Self::CountOutOfRange => formatter.write_str("Value must be within range [1;99]"),
        }
    }
}

impl core::error::Error for SavedItemError {}

#[derive(Serialize, Deserialize)]
struct SavedItemRepr {
    id: ResourceLocationBuf,
    #[serde(default, skip_serializing_if = "is_default")]
    count: Bounded<1, 99, 1>,
    #[serde(default, skip_serializing_if = "NbtCompound::is_empty")]
    components: NbtCompound,
}

impl SavedItemRepr {
    fn item(self) -> Result<SavedItem, SavedItemError> {
        let count = u8::try_from(self.count.0)
            .ok()
            .and_then(Count::new)
            .ok_or(SavedItemError::CountOutOfRange)?;
        SavedItem::new(self.id, count, self.components)
    }
}

impl Serialize for SavedItem {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SavedItemRepr {
            id: self.id.clone(),
            count: Bounded(i32::from(self.count.get())),
            components: self.components.clone(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SavedItem {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SavedItemVisitor;

        impl<'de> Visitor<'de> for SavedItemVisitor {
            type Value = SavedItem;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("an item id or an item stack")
            }

            fn visit_str<E: serde::de::Error>(self, id: &str) -> Result<SavedItem, E> {
                let id = ResourceLocationBuf::deserialize(value::StrDeserializer::<E>::new(id))?;
                SavedItem::new(id, Count::ONE, NbtCompound::new()).map_err(E::custom)
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<SavedItem, A::Error> {
                SavedItemRepr::deserialize(value::MapAccessDeserializer::new(map))?
                    .item()
                    .map_err(A::Error::custom)
            }
        }

        deserializer.deserialize_any(SavedItemVisitor)
    }
}
