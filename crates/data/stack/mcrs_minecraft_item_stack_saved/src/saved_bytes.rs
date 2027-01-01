use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::NameIds;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::SavedSeed;
use mcrs_minecraft_nbt::TagRef;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use serde::de::DeserializeSeed;

use mcrs_minecraft_item_stack::SavedError;

pub fn read_saved_bytes<'value, 'output, L: NameIds>(
    component: ComponentType,
    value: impl Into<TagRef<'value>>,
    names: &L,
    output: &'output mut Vec<u8>,
) -> Result<Option<&'output [u8]>, SavedError> {
    let start = output.len();
    let Some(seed) = SavedSeed::new(SHAPES, component, names, output) else {
        return Ok(None);
    };
    if seed.deserialize(TagDeserializer(value.into())).is_err() {
        output.truncate(start);
        return Err(SavedError::BadShapedValue(component));
    }
    Ok(output.get(start..))
}
