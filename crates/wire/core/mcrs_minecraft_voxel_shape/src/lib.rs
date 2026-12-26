#![no_std]

extern crate alloc;

mod aabb;
mod face_area;
mod face_mask;
mod outline_edges;
mod prepared_box;
mod shape_registry;
mod voxel_shape;

pub use aabb::Aabb;
pub use face_area::{FULL_FACE, FaceRect, covers, fill_face_area, has_area, is_full_face};
pub use face_mask::{FACE_RESOLUTION, FaceMask};
pub use outline_edges::{OutlineEdge, outline_edges};
pub use shape_registry::ShapeRegistry;
pub use voxel_shape::{ShapeRepr, VoxelShape};
