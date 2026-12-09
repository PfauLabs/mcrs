use mcrs_minecraft_registries::Named;
use serde::Deserializer;
use serde::de::DeserializeSeed;

use crate::kind::ItemComponentValue;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;

pub(crate) struct ComponentValueSeed(pub(crate) DataComponentType);

impl<'de> DeserializeSeed<'de> for ComponentValueSeed {
    type Value = ItemComponentValue<Named>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        ItemComponentValue::deserialize_value(self.0, deserializer)
    }
}
