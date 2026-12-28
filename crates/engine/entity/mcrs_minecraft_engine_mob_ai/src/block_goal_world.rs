use crate::ai_candidates::AiCandidates;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::With;
use bevy_ecs::system::Local;
use bevy_ecs::system::Res;
use bevy_ecs::system::Single;
use bevy_ecs::system::SystemParam;
use core::ops::RangeInclusive;
use glam::DVec3;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_mob_navigation::MobBlocks;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::AiScratch;
use mcrs_minecraft_mob_ai::Candidate;
use mcrs_minecraft_mob_ai::CellFlags;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::GroundCell;
use mcrs_minecraft_mob_ai::Seeker;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::nearest_target;
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_pathfind::block_path_type;
use mcrs_minecraft_volume::Volume;
use mcrs_voxel::BlockPos;

const GRASS_WALK_VALUE: f32 = 10.0;
const OTHER_WALK_VALUE: f32 = 0.5;
const SIGHT_RANGE: f64 = 128.0;

pub(crate) struct BlockGoalWorld<'a> {
    pub(crate) candidates: &'a AiCandidates<'a, 'a>,
    pub(crate) blocks: MobBlocks<'a>,
    pub(crate) malus: Option<&'a MalusTable>,
}

impl BlockGoalWorld<'_> {
    fn malus(&self, at: BlockPos) -> f32 {
        let lowest_y = *self.blocks.blocks.block_ys().start();
        let kind = block_path_type(at, lowest_y, |at| self.blocks.state(at).path);
        self.malus
            .map_or_else(|| kind.default_malus(), |malus| malus.get(kind))
    }
}

impl TargetCandidates for BlockGoalWorld<'_> {
    fn candidate(&self, key: EntityUuid) -> Option<Candidate> {
        self.candidates.candidate(key)
    }

    fn each_of_types(&self, bounds: Aabb, types: &[EntityType], each: impl FnMut(Candidate)) {
        self.candidates.each_of_types(bounds, types, each);
    }
}

impl GoalWorld for BlockGoalWorld<'_> {
    fn build_height(&self) -> RangeInclusive<i32> {
        self.blocks.blocks.block_ys()
    }

    fn cell(&self, at: BlockPos) -> GroundCell {
        let here = self.blocks.state(at);
        let below = self.blocks.state(at.below());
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
                self.blocks
                    .table
                    .shape_without_context(here.class)
                    .is_none(),
                CellFlags::NO_COLLISION,
            ),
        ];
        let flags = marks
            .into_iter()
            .filter(|(set, _)| *set)
            .fold(CellFlags::NONE, |flags, (_, flag)| flags.union(flag));
        GroundCell {
            flags,
            malus: self.malus(at),
            walk_value: if below.flags.contains(BlockFlags::GRASS_BLOCK) {
                GRASS_WALK_VALUE
            } else {
                OTHER_WALK_VALUE
            },
        }
    }

    fn line_of_sight(&self, from: DVec3, to: DVec3) -> bool {
        from.distance_squared(to) <= SIGHT_RANGE * SIGHT_RANGE && self.blocks.sight_clear(from, to)
    }
}

#[derive(SystemParam)]
pub struct MobTargets<'w, 's> {
    dimension: Single<'w, 's, Entity, With<Dimension>>,
    world: WorldView<'w, 's>,
    tables: Res<'w, Baked<Tables>>,
    difficulty: Res<'w, WorldDifficulty>,
    candidates: AiCandidates<'w, 's>,
    scratch: Local<'s, AiScratch>,
}

impl MobTargets<'_, '_> {
    pub fn nearest(
        &mut self,
        mob: Entity,
        types: &[EntityType],
        range: f64,
        accepts: impl Fn(Entity, &Candidate) -> bool,
    ) -> Option<EntityUuid> {
        let mut bounds = None;
        let own = self.candidates.mob(mob, |_, own_bounds| {
            bounds = Some(own_bounds);
            true
        })?;
        let seeker = Seeker {
            key: own.key,
            position: own.position,
            eye: own.eye(),
            bounds: bounds?,
            difficulty: self.difficulty.difficulty(),
            range,
        };
        let blocks = self.world.get(*self.dimension)?;
        let world = BlockGoalWorld {
            candidates: &self.candidates,
            blocks: MobBlocks {
                blocks: &blocks,
                table: &self.tables.collision,
            },
            malus: None,
        };
        nearest_target(
            &world,
            &seeker,
            types,
            |candidate| {
                self.candidates
                    .entity(candidate.key)
                    .is_some_and(|entity| accepts(entity, candidate))
            },
            &mut self.scratch,
        )
    }
}
