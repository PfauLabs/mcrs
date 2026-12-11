use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::SavedSeed;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use serde::de::DeserializeSeed;

use mcrs_minecraft_item_stack::SavedError;

pub fn read_saved_bytes<'output, L: NameLookup>(
    component: ComponentType,
    value: &NbtTag,
    names: &L,
    output: &'output mut Vec<u8>,
) -> Result<Option<&'output [u8]>, SavedError> {
    let start = output.len();
    let Some(seed) = SavedSeed::new(SHAPES, component, names, output) else {
        return Ok(None);
    };
    if seed.deserialize(TagDeserializer(value)).is_err() {
        output.truncate(start);
        return Err(SavedError::BadShapedValue(component));
    }
    Ok(output.get(start..))
}
