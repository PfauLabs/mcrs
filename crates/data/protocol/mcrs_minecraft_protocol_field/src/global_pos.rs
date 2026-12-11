use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_wire::{Decode, Encode};
use mcrs_voxel::BlockPos;

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct GlobalPos {
    pub dimension: ResourceKeyBuf<Dimension>,
    pub pos: BlockPos,
}
