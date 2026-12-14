use mcrs_voxel::BlockPos;

use crate::water_contact::WaterContact;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetCell {
    pub pos: BlockPos,
    pub water: WaterContact,
}
