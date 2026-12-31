use mcrs_minecraft_codec::cut_int_value;
use mcrs_minecraft_data_value::{data_value, free_nbt};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::{Deserialize, Serialize};

use crate::{TextSerde, TextTypes};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemHover {
    pub id: ResourceLocationBuf,
    #[serde(
        default = "one",
        deserialize_with = "cut_int_value",
        skip_serializing_if = "is_one"
    )]
    pub count: i32,
    #[serde(
        default,
        deserialize_with = "free_nbt",
        skip_serializing_if = "NbtCompound::is_empty"
    )]
    pub components: NbtCompound,
}

impl TextTypes for ItemHover {
    type EntityKey = ResourceLocationBuf;
    type Dialog = DialogRef;
}

impl TextSerde for ItemHover {}

const fn one() -> i32 {
    1
}

fn is_one(count: &i32) -> bool {
    *count == 1
}

#[data_value]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DialogRef {
    Reference(ResourceLocationBuf),
    Inline(#[serde(deserialize_with = "free_nbt")] NbtCompound),
}
