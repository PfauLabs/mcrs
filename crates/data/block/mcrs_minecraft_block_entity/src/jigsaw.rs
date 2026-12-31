use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};
use serde::{Deserialize, Serialize};

use crate::JigsawFront;
use crate::client_data::{apply_load_defaults, client_form};

pub const EMPTY_LABEL: ResourceLocation<'static> = rl!("minecraft:empty");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Joint {
    Rollable,
    Aligned,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct JigsawData {
    pub name: ResourceLocationBuf,
    pub pool: ResourceLocationBuf,
    pub target: ResourceLocationBuf,
    pub joint: Joint,
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub placement_priority: i32,
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub selection_priority: i32,
    pub final_state: String,
}

impl JigsawData {
    pub fn load(mut compound: NbtCompound, front: JigsawFront) -> Result<Self, Error> {
        apply_load_defaults(BlockEntityType::Jigsaw, &mut compound, front);
        let form = client_form(BlockEntityType::Jigsaw, &compound);
        let loaded = form.differs.map_or(compound, |differs| *differs);
        from_tag(NbtTag::Compound(loaded))
    }
}
