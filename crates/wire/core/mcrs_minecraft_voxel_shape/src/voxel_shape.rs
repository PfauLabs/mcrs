use alloc::boxed::Box;
use alloc::vec::Vec;

use glam::Vec3;
use mcrs_minecraft_core::Direction;

use crate::Aabb;
use crate::face_mask::{FACE_MASK_EMPTY, FACE_MASK_FULL, FACE_RESOLUTION, FaceMask};
use crate::prepared_box::{self, EPSILON, PreparedBox};

#[derive(Debug)]
pub enum ShapeRepr {
    Empty,
    Block,
    Boxes(Box<[Aabb]>),
}

static EMPTY: VoxelShape = VoxelShape {
    repr: ShapeRepr::Empty,
    bounds: Aabb {
        min: Vec3::ZERO,
        max: Vec3::ZERO,
    },
    occludes_full_block: false,
    face_masks: [FACE_MASK_EMPTY; 6],
};

static BLOCK: VoxelShape = VoxelShape {
    repr: ShapeRepr::Block,
    bounds: Aabb {
        min: Vec3::ZERO,
        max: Vec3::ONE,
    },
    occludes_full_block: true,
    face_masks: [FACE_MASK_FULL; 6],
};

#[derive(Debug)]
pub struct VoxelShape {
    pub repr: ShapeRepr,
    pub bounds: Aabb,
    pub(crate) occludes_full_block: bool,
    pub(crate) face_masks: [FaceMask; 6],
}

impl VoxelShape {
    #[inline]
    pub fn empty() -> &'static VoxelShape {
        &EMPTY
    }

    #[inline]
    pub fn block() -> &'static VoxelShape {
        &BLOCK
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        matches!(self.repr, ShapeRepr::Empty)
    }

    #[inline]
    pub fn occludes_full_block(&self) -> bool {
        self.occludes_full_block
    }

    #[inline]
    pub fn face_mask(&self, dir: Direction) -> &FaceMask {
        let [down, up, north, south, west, east] = &self.face_masks;
        match dir {
            Direction::Down => down,
            Direction::Up => up,
            Direction::North => north,
            Direction::South => south,
            Direction::West => west,
            Direction::East => east,
        }
    }

    pub fn face_occludes(&self, other: &VoxelShape, dir: Direction) -> bool {
        let mine = self.face_mask(dir);
        let theirs = other.face_mask(dir.opposite());
        mine.iter()
            .zip(theirs.iter())
            .all(|(a, b)| a | b == u64::MAX)
    }

    pub fn from_boxes(boxes: &[Aabb]) -> VoxelShape {
        let mut off_grid = false;
        let prepared: Vec<PreparedBox> = boxes
            .iter()
            .filter_map(|b| PreparedBox::clip(b, &mut off_grid))
            .collect();
        if off_grid {
            tracing::warn!(
                ?boxes,
                "block shape is finer than 1/{FACE_RESOLUTION}; occlusion is rounded to the grid"
            );
        }

        if prepared.is_empty() {
            return VoxelShape {
                repr: ShapeRepr::Empty,
                bounds: Aabb {
                    min: Vec3::ZERO,
                    max: Vec3::ZERO,
                },
                occludes_full_block: false,
                face_masks: [FACE_MASK_EMPTY; 6],
            };
        }

        if prepared_box::fills_unit_cube(&prepared) {
            return VoxelShape {
                repr: ShapeRepr::Block,
                bounds: Aabb {
                    min: Vec3::ZERO,
                    max: Vec3::ONE,
                },
                occludes_full_block: true,
                face_masks: [FACE_MASK_FULL; 6],
            };
        }

        let face_masks = Direction::ALL.map(|dir| {
            let (axis, positive) = prepared_box::face_axis(dir);
            let (u, v) = prepared_box::tangent_axes(axis);
            let mut mask = FACE_MASK_EMPTY;
            for p in &prepared {
                let reaches = if positive {
                    prepared_box::along(axis, p.hi) >= 1.0 - EPSILON
                } else {
                    prepared_box::along(axis, p.lo) <= EPSILON
                };
                if reaches {
                    prepared_box::fill(
                        &mut mask,
                        prepared_box::along(u, p.cell_lo),
                        prepared_box::along(u, p.cell_hi),
                        prepared_box::along(v, p.cell_lo),
                        prepared_box::along(v, p.cell_hi),
                    );
                }
            }
            mask
        });

        let mut min = Vec3::ONE;
        let mut max = Vec3::ZERO;
        for p in &prepared {
            min = min.min(Vec3::from(p.lo));
            max = max.max(Vec3::from(p.hi));
        }

        VoxelShape {
            repr: ShapeRepr::Boxes(
                prepared
                    .iter()
                    .map(|p| Aabb {
                        min: Vec3::from(p.lo),
                        max: Vec3::from(p.hi),
                    })
                    .collect(),
            ),
            bounds: Aabb { min, max },
            occludes_full_block: false,
            face_masks,
        }
    }
}
