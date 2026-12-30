use alloc::vec::Vec;

use mcrs_voxel::{BlockStateId, StateTable};

use crate::{Aabb, BlockFlags, BlockMotion, InsideEffect, PathType, Shape};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShapeId(pub(crate) u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeClass {
    Empty,
    FullCube,
    OneBox(ShapeId),
    Compound(ShapeId),
    Scaffolding { bottom: bool },
    PowderSnow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StateCollision {
    pub class: ShapeClass,
    pub flags: BlockFlags,
    pub inside: InsideEffect,
    pub inside_shape: InsideShape,
    pub motion: BlockMotion,
    pub path: PathType,
    pub fluid_amount: u8,
    pub floor: Floor,
}

const _: () = assert!(size_of::<StateCollision>() == 44);

impl StateCollision {
    pub const AIR: StateCollision = StateCollision {
        class: ShapeClass::Empty,
        flags: BlockFlags::AIR,
        inside: InsideEffect::None,
        inside_shape: InsideShape::FullCube,
        motion: BlockMotion::DEFAULT,
        path: PathType::Open,
        fluid_amount: 0,
        floor: Floor::Other,
    };

    #[must_use]
    pub fn acts_inside(&self) -> bool {
        self.inside != InsideEffect::None
            || self
                .flags
                .intersects(BlockFlags::INSIDE_ACTION | BlockFlags::FALL_DAMAGE_RESETTING)
    }

    #[must_use]
    pub fn holds_fluid_of(&self, other: &Self) -> bool {
        let fluid = BlockFlags::FLUID | BlockFlags::WATER;
        self.flags.contains(BlockFlags::FLUID)
            && (self.flags ^ other.flags) & fluid == BlockFlags::empty()
    }

    #[must_use]
    pub fn is_solid(&self) -> bool {
        self.class != ShapeClass::Empty || self.flags.contains(BlockFlags::MOVING_PISTON)
    }

    pub(crate) fn key(&self) -> StateKey {
        let Self {
            class,
            flags,
            inside,
            inside_shape,
            motion,
            path,
            fluid_amount,
            floor,
        } = *self;
        let class = match class {
            ShapeClass::Empty => (0, 0),
            ShapeClass::FullCube => (1, 0),
            ShapeClass::OneBox(id) => (2, id.0),
            ShapeClass::Compound(id) => (3, id.0),
            ShapeClass::Scaffolding { bottom } => (4, u32::from(bottom)),
            ShapeClass::PowderSnow => (5, 0),
        };
        let inside_shape = match inside_shape {
            InsideShape::FullCube => (0, 0, 0),
            InsideShape::Boxes(range) => (1, range.start, range.end),
            InsideShape::Collision => (2, 0, 0),
        };
        StateKey {
            class,
            flags: flags.bits(),
            inside: inside as u8,
            inside_shape,
            motion: [
                motion.friction.to_bits(),
                motion.speed_factor.to_bits(),
                motion.jump_factor.to_bits(),
                motion.bounce.to_bits(),
            ],
            path,
            fluid_amount,
            floor: floor as u8,
        }
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct StateKey {
    class: (u8, u32),
    flags: u32,
    inside: u8,
    inside_shape: (u8, u32, u32),
    motion: [u32; 4],
    path: PathType,
    fluid_amount: u8,
    floor: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CollisionTable {
    pub(crate) states: StateTable<StateCollision>,
    pub(crate) shapes: Vec<Shape>,
    pub(crate) inside_boxes: Vec<Aabb>,
    pub(crate) powder_snow_deep_inside: BoxRange,
    pub(crate) full_cube: ShapeId,
    pub(crate) scaffolding_top: ShapeId,
    pub(crate) scaffolding_bottom: ShapeId,
    pub(crate) powder_snow_deep: ShapeId,
}

impl CollisionTable {
    #[must_use]
    pub fn state(&self, id: BlockStateId) -> StateCollision {
        self.states.get(id).copied().unwrap_or(StateCollision::AIR)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.states.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    #[must_use]
    pub fn shape(&self, id: ShapeId) -> Option<&Shape> {
        self.shapes.get(id.0 as usize)
    }

    #[must_use]
    pub fn full_cube(&self) -> ShapeId {
        self.full_cube
    }

    #[must_use]
    pub fn inside_boxes(&self, range: BoxRange) -> &[Aabb] {
        self.inside_boxes
            .get(range.start as usize..range.end as usize)
            .unwrap_or(&[])
    }

    #[must_use]
    pub fn shape_without_context(&self, class: ShapeClass) -> Option<&Shape> {
        match class {
            ShapeClass::Empty | ShapeClass::PowderSnow => None,
            ShapeClass::FullCube => self.shape(self.full_cube),
            ShapeClass::OneBox(id) | ShapeClass::Compound(id) => self.shape(id),
            ShapeClass::Scaffolding { .. } => self.shape(self.scaffolding_top),
        }
    }

    #[must_use]
    pub fn top_without_context(&self, class: ShapeClass) -> f64 {
        self.shape_without_context(class).map_or(0.0, Shape::top)
    }

    #[must_use]
    pub fn scaffolding_top(&self) -> ShapeId {
        self.scaffolding_top
    }

    #[must_use]
    pub fn scaffolding_bottom(&self) -> ShapeId {
        self.scaffolding_bottom
    }

    #[must_use]
    pub fn powder_snow_deep(&self) -> ShapeId {
        self.powder_snow_deep
    }

    #[must_use]
    pub fn powder_snow_deep_inside(&self) -> BoxRange {
        self.powder_snow_deep_inside
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Floor {
    #[default]
    Other,
    Grass,
    Mycelium,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InsideShape {
    #[default]
    FullCube,
    Boxes(BoxRange),
    Collision,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoxRange {
    pub(crate) start: u32,
    pub(crate) end: u32,
}
