use core::ops::RangeInclusive;

use glam::DVec3;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::CollisionTable;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_collision_shape::Shape;
use mcrs_minecraft_collision_shape::ShapeClass;
use mcrs_minecraft_collision_shape::StateCollision;
use mcrs_minecraft_collision_world::CollisionSection;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::SectionLookup;
use mcrs_minecraft_collision_world::SectionMasks;
use mcrs_minecraft_collision_world::WorldBorder;
use mcrs_minecraft_collision_world::sight_clear;
use mcrs_minecraft_engine_entity_motion::takes_step;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_minecraft_volume::SectionBlocks;
use mcrs_minecraft_volume::Unavailable;
use mcrs_minecraft_volume::Volume;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;

const UNLOADED: StateCollision = StateCollision {
    class: ShapeClass::FullCube,
    flags: BlockFlags::LEGACY_SOLID,
    path: PathType::Blocked,
    ..StateCollision::AIR
};

#[derive(Clone, Copy, Debug)]
pub struct MobBlocks<'a> {
    pub blocks: &'a DimensionView<'a>,
    pub table: &'a CollisionTable,
}

pub(crate) struct Unmasked<'a>(&'a DimensionView<'a>);

pub(crate) struct UnmaskedSection<'s>(<DimensionView<'s> as BlockVolume>::Section<'s>);

impl<'a> MobBlocks<'a> {
    #[must_use]
    pub fn build_height(&self) -> RangeInclusive<i32> {
        let bounds = self.blocks.bounds();
        bounds.min.y..=bounds.max.y
    }

    #[must_use]
    pub fn state(&self, at: BlockPos) -> StateCollision {
        match self.blocks.block(at) {
            Ok(state) => self.table.state(state),
            Err(Unavailable::Outside) => StateCollision::AIR,
            Err(Unavailable::Unloaded | Unavailable::Foreign) => UNLOADED,
        }
    }

    #[must_use]
    pub fn takes_step(&self, position: DVec3, held: bool) -> bool {
        takes_step(&self.unmasked(), position, held)
    }

    #[must_use]
    pub fn sight_clear(&self, from: DVec3, to: DVec3) -> bool {
        sight_clear(&self.unmasked(), self.table, from, to)
    }

    pub(crate) fn unmasked(&self) -> Unmasked<'a> {
        Unmasked(self.blocks)
    }

    pub(crate) fn holds(&self, at: BlockPos, flags: BlockFlags) -> bool {
        self.state(at).flags.intersects(flags)
    }

    pub(crate) fn feet_top(&self, at: BlockPos) -> Option<f64> {
        let state = self.state(at);
        if state.flags.intersects(BlockFlags::DOOR | BlockFlags::FENCE) {
            return None;
        }
        let shape = self.table.shape_without_context(state.class)?;
        Some(f64::from(at.y) + shape.top())
    }

    pub(crate) fn floor_level(&self, at: BlockPos) -> Option<f64> {
        let below = self.state(at.below());
        if below.flags.contains(BlockFlags::AIR) {
            return None;
        }
        let top = self
            .table
            .shape_without_context(below.class)
            .map_or(0.0, Shape::top);
        Some(f64::from(at.y) - 1.0 + top)
    }
}

impl CollisionWorld for Unmasked<'_> {
    type Section<'s>
        = UnmaskedSection<'s>
    where
        Self: 's;

    fn section(&self, at: SectionPos) -> SectionLookup<Self::Section<'_>> {
        match self.0.section(at) {
            Ok(blocks) => SectionLookup::Loaded(UnmaskedSection(blocks)),
            Err(Unavailable::Outside) => SectionLookup::Outside,
            Err(Unavailable::Unloaded | Unavailable::Foreign) => SectionLookup::Unloaded,
        }
    }

    fn border(&self) -> Option<&WorldBorder> {
        None
    }
}

impl CollisionSection for UnmaskedSection<'_> {
    fn masks(&self) -> Option<&SectionMasks> {
        None
    }

    fn state(&self, at: LocalPos) -> BlockStateId {
        self.0.get(at)
    }
}
