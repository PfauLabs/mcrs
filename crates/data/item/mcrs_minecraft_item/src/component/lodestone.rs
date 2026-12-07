use mcrs_minecraft_codec::{default_true, is_true};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_voxel::BlockPos;
use serde::{Deserialize, Serialize};

use crate::component::common::IntArray;
use mcrs_minecraft_wire::{Decode, Encode};

mod pos {
    use super::*;

    pub(super) fn serialize<S: serde::Serializer>(pos: &BlockPos, s: S) -> Result<S::Ok, S::Error> {
        IntArray([pos.x, pos.y, pos.z]).serialize(s)
    }

    pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<BlockPos, D::Error> {
        let IntArray([x, y, z]) = IntArray::deserialize(d)?;
        Ok(BlockPos::new(x, y, z))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct GlobalPos {
    pub dimension: ResourceKeyBuf<Dimension>,
    #[serde(with = "pos")]
    pub pos: BlockPos,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct LodestoneTracker {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<GlobalPos>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub tracked: bool,
}

impl Default for LodestoneTracker {
    fn default() -> Self {
        LodestoneTracker {
            target: None,
            tracked: true,
        }
    }
}
