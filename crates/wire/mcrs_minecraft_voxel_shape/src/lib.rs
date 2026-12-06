#![no_std]

extern crate alloc;

mod aabb;
mod face_mask;
mod prepared_box;
mod shape_registry;
mod shape_repr;
mod voxel_shape;

pub use aabb::Aabb;
pub use face_mask::{FACE_MASK_EMPTY, FACE_MASK_FULL, FACE_RESOLUTION, FaceMask};
pub use shape_registry::ShapeRegistry;
pub use shape_repr::ShapeRepr;
pub use voxel_shape::VoxelShape;
