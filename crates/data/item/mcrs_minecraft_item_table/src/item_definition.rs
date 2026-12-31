use alloc::collections::BTreeMap;
use alloc::string::String;

use mcrs_minecraft_data_value::free_nbt;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ItemDefinitionFile {
    pub format_version: String,
    #[serde(rename = "minecraft:item")]
    pub item: ItemDefinition,
}

#[derive(Debug, Deserialize)]
pub struct ItemDefinition {
    pub description: Description,
    #[serde(deserialize_with = "free_nbt")]
    pub components: BTreeMap<ResourceLocationBuf, NbtTag>,
    #[serde(default)]
    pub block_placer: Option<ResourceLocationBuf>,
    #[serde(default, deserialize_with = "free_nbt")]
    pub crafting_remainder: Option<NbtTag>,
}

#[derive(Debug, Deserialize)]
pub struct Description {
    pub identifier: ResourceLocationBuf,
    pub protocol_id: u16,
}
