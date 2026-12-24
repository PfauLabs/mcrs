use glam::DVec3;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_collision_shape::StateCollision;
use mcrs_minecraft_engine_mob_navigation::MobBlocks;
use mcrs_minecraft_mob_ai::BuildHeight;
use mcrs_minecraft_mob_ai::CellFlags;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::GroundCell;
use mcrs_voxel::BlockPos;

const GRASS_WALK_VALUE: f32 = 10.0;
const OTHER_WALK_VALUE: f32 = 0.5;
const SIGHT_RANGE: f64 = 128.0;

pub(crate) struct BlockGoalWorld<'a>(pub(crate) MobBlocks<'a>);

impl BlockGoalWorld<'_> {
    fn block_path_type(
        &self,
        at: BlockPos,
        here: StateCollision,
        below: StateCollision,
    ) -> PathType {
        if here.path != PathType::Open || at.y <= *self.0.build_height().start() {
            return here.path;
        }
        if let Some(path) = PathType::over(below.path) {
            return path;
        }
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let neighbour = self.0.state(at.offset(dx, dy, dz)).path;
                    if let Some(path) = neighbour.as_neighbour() {
                        return path;
                    }
                }
            }
        }
        PathType::Walkable
    }
}

impl GoalWorld for BlockGoalWorld<'_> {
    fn build_height(&self) -> BuildHeight {
        let (min, max) = self.0.build_height().into_inner();
        BuildHeight { min, max }
    }

    fn cell(&self, at: BlockPos) -> GroundCell {
        let here = self.0.state(at);
        let below = self.0.state(at.below());
        let marks = [
            (
                below.flags.contains(BlockFlags::SOLID_RENDER),
                CellFlags::STABLE_FLOOR,
            ),
            (
                here.flags.contains(BlockFlags::LEGACY_SOLID),
                CellFlags::LEGACY_SOLID,
            ),
            (here.flags.contains(BlockFlags::WATER), CellFlags::WATER),
            (
                self.0.table.shape_without_context(here.class).is_none(),
                CellFlags::NO_COLLISION,
            ),
        ];
        let flags = marks
            .into_iter()
            .filter(|(set, _)| *set)
            .fold(CellFlags::NONE, |flags, (_, flag)| flags.union(flag));
        GroundCell {
            flags,
            malus: self.block_path_type(at, here, below).default_malus(),
            walk_value: if below.flags.contains(BlockFlags::GRASS_BLOCK) {
                GRASS_WALK_VALUE
            } else {
                OTHER_WALK_VALUE
            },
        }
    }

    fn line_of_sight(&self, from: DVec3, to: DVec3) -> bool {
        from.distance_squared(to) <= SIGHT_RANGE * SIGHT_RANGE && self.0.sight_clear(from, to)
    }
}
