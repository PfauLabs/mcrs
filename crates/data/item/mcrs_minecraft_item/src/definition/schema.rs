use mcrs_minecraft_resource::ResourceLocationBuf;

use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::Deserialize;
use serde::de::IgnoredAny;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDefinitionFile {
    pub format_version: String,
    #[serde(rename = "minecraft:item")]
    pub item: ItemDefinition,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDefinition {
    pub description: Description,
    pub components: IgnoredAny,
    #[serde(default)]
    pub block_placer: Option<ResourceLocationBuf>,
    #[serde(default)]
    pub crafting_remainder: Option<NbtTag>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    pub identifier: ResourceLocationBuf,
    pub protocol_id: u16,
}
