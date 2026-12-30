#![no_std]

extern crate alloc;

mod aabb;
mod axis;
mod block_flags;
mod block_motion;
mod cell_grid;
mod collider;
mod collision_table;
mod collision_table_builder;
mod fluid_walls;
mod grid_lines;
mod inside_effect;
mod normalized;
mod path_type;
mod shape;
mod tolerance;

pub use aabb::Aabb;
pub use axis::Axis;
pub use block_flags::BlockFlags;
pub use block_motion::BlockMotion;
pub use collider::BorderRegion;
pub use collider::Collider;
pub use collision_table::BoxRange;
pub use collision_table::CollisionTable;
pub use collision_table::Floor;
pub use collision_table::InsideShape;
pub use collision_table::ShapeClass;
pub use collision_table::ShapeId;
pub use collision_table::StateCollision;
pub use collision_table_builder::CollisionTableBuilder;
pub use collision_table_builder::ContextShape;
pub use collision_table_builder::InsideBoxes;
pub use collision_table_builder::StateSpec;
pub use fluid_walls::FLUID_WALLS;
pub use inside_effect::InsideEffect;
pub use normalized::normalized;
pub use path_type::PathType;
pub use shape::Shape;
pub use tolerance::CLIP;
pub use tolerance::COLLISION;
pub use tolerance::SUPPORT_DEPTH;
