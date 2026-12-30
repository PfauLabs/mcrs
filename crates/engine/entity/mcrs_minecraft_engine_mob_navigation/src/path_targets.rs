use bevy_ecs::system::Query;
use mcrs_minecraft_engine_entity::EntityIndex;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::PathFailure;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_pathfind::ground_target;
use mcrs_minecraft_volume::Volume;
use mcrs_voxel::BlockPos;

use crate::MobBlocks;

pub(crate) struct PathTargets<'a> {
    pub(crate) index: &'a EntityIndex,
    pub(crate) positions: &'a Query<'a, 'a, &'static Transform>,
    pub(crate) blocks: MobBlocks<'a>,
}

impl PathTargets<'_> {
    pub(crate) fn locate(&self, target: PathTarget) -> Result<BlockPos, PathFailure> {
        let at = match target {
            PathTarget::Block(at) => at,
            PathTarget::Entity(key) => self.block_of(key).ok_or(PathFailure::TargetGone)?,
        };
        ground_target(
            &self.blocks.unmasked(),
            self.blocks.table,
            self.blocks.blocks.block_ys(),
            at,
        )
        .ok_or(PathFailure::ColumnNotLoaded)
    }

    fn block_of(&self, key: EntityUuid) -> Option<BlockPos> {
        let transform = self.positions.get(self.index.get(key)?).ok()?;
        Some(BlockPos::from(transform.translation))
    }
}
