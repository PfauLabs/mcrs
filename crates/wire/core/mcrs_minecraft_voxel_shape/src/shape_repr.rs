use alloc::boxed::Box;

use crate::Aabb;

#[derive(Debug)]
pub enum ShapeRepr {
    Empty,
    Block,
    Boxes(Box<[Aabb]>),
}
