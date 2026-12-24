use bevy_ecs::system::Query;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_mob::MobIndex;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::PathFailure;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_pathfind::PathTypeTable;
use mcrs_minecraft_pathfind::ground_target;
use mcrs_voxel::BlockPos;

use crate::ai_players::AiPlayers;
use crate::sight_blocks::SightBlocks;

pub(crate) struct PathTargets<'a> {
    pub(crate) players: &'a AiPlayers<'a, 'a, 'a>,
    pub(crate) mobs: Option<&'a MobIndex>,
    pub(crate) bodies: &'a Query<'a, 'a, (&'static EntityUuid, &'static Body)>,
    pub(crate) blocks: &'a SightBlocks<'a>,
    pub(crate) types: &'a PathTypeTable,
}

impl PathTargets<'_> {
    pub(crate) fn locate(&self, target: PathTarget) -> Result<BlockPos, PathFailure> {
        let at = match target {
            PathTarget::Block(at) => at,
            PathTarget::Entity(key) => self.block_of(key).ok_or(PathFailure::TargetGone)?,
        };
        let height = self.blocks.build_height();
        ground_target(self.blocks, self.types, height.min..=height.max, at)
            .ok_or(PathFailure::ColumnNotLoaded)
    }

    fn block_of(&self, key: EntityUuid) -> Option<BlockPos> {
        let position = |(_, body): (&EntityUuid, &Body)| body.state().position;
        let mob = self.mobs.and_then(|mobs| mobs.get(key));
        mob.and_then(|mob| self.bodies.get(mob).ok())
            .map(position)
            .or_else(|| self.players.position(key))
            .or_else(|| {
                let mut bodies = self.bodies.iter();
                bodies.find(|(body_key, _)| **body_key == key).map(position)
            })
            .map(BlockPos::from)
    }
}
