use bevy_ecs::prelude::With;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_mob::EntityIndex;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::PathFailure;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_pathfind::PathTypeTable;
use mcrs_minecraft_pathfind::ground_target;
use mcrs_voxel::BlockPos;

use crate::MobBlocks;

pub(crate) struct PathTargets<'a> {
    pub(crate) players: &'a Query<'a, 'a, &'static Transform, With<Player>>,
    pub(crate) index: &'a EntityIndex,
    pub(crate) bodies: &'a Query<'a, 'a, &'static Body>,
    pub(crate) blocks: MobBlocks<'a>,
    pub(crate) types: &'a PathTypeTable,
}

impl PathTargets<'_> {
    pub(crate) fn locate(&self, target: PathTarget) -> Result<BlockPos, PathFailure> {
        let at = match target {
            PathTarget::Block(at) => at,
            PathTarget::Entity(key) => self.block_of(key).ok_or(PathFailure::TargetGone)?,
        };
        ground_target(
            &self.blocks.unmasked(),
            self.types,
            self.blocks.build_height(),
            at,
        )
        .ok_or(PathFailure::ColumnNotLoaded)
    }

    fn block_of(&self, key: EntityUuid) -> Option<BlockPos> {
        let entity = self.index.get(key)?;
        let position = match self.players.get(entity) {
            Ok(transform) => transform.translation,
            Err(_) => self.bodies.get(entity).ok()?.state().position,
        };
        Some(BlockPos::from(position))
    }
}
