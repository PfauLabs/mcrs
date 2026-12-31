use std::collections::BTreeMap;

use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use serde::{Deserialize, Serialize};

use crate::Text;

fn one_f32() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FurnaceData {
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub x: i32,
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub y: i32,
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub z: i32,
    #[serde(default)]
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub cooking_time_spent: i32,
    #[serde(default)]
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub cooking_total_time: i32,
    #[serde(default)]
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub lit_time_remaining: i32,
    #[serde(default)]
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub lit_total_time: i32,
    #[serde(default = "one_f32")]
    pub speed_multiplier: f32,
    #[serde(rename = "Items", default)]
    pub items: Vec<NbtCompound>,
    #[serde(
        rename = "RecipesUsed",
        default,
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub recipes_used: BTreeMap<String, i32>,
    #[serde(
        rename = "CustomName",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub custom_name: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock: Option<NbtTag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub components: Option<NbtCompound>,
}
