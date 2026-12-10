use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::SHAPES;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use serde::de::DeserializeSeed;

use crate::SavedError;

pub fn read_saved_bytes<L: NameLookup>(
    component: ComponentType,
    value: &NbtTag,
    names: &L,
) -> Result<Option<Vec<u8>>, SavedError> {
    let mut bytes = Vec::new();
    let Some(seed) = SHAPES.saved_seed(component, names, &mut bytes) else {
        return Ok(None);
    };
    seed.deserialize(TagDeserializer(value.clone()))
        .map_err(|_| SavedError::BadShapedValue(component))?;
    Ok(Some(bytes))
}
