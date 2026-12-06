use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use crate::{ShapeRepr, VoxelShape};

#[derive(Default)]
pub struct ShapeRegistry {
    entries: Vec<&'static VoxelShape>,
}

impl ShapeRegistry {
    pub fn new() -> Self {
        Self {
            entries: vec![VoxelShape::empty(), VoxelShape::block()],
        }
    }

    pub fn intern(&mut self, shape: VoxelShape) -> &'static VoxelShape {
        if let Some(existing) = self
            .entries
            .iter()
            .find(|entry| shapes_equal(entry, &shape))
        {
            return existing;
        }
        let leaked: &'static VoxelShape = Box::leak(Box::new(shape));
        self.entries.push(leaked);
        leaked
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.len() <= 2
    }

    #[inline]
    pub fn entries(&self) -> &[&'static VoxelShape] {
        &self.entries
    }
}

fn shapes_equal(a: &VoxelShape, b: &VoxelShape) -> bool {
    if a.bounds != b.bounds
        || a.occludes_full_block != b.occludes_full_block
        || a.face_masks != b.face_masks
    {
        return false;
    }
    match (&a.repr, &b.repr) {
        (ShapeRepr::Empty, ShapeRepr::Empty) => true,
        (ShapeRepr::Block, ShapeRepr::Block) => true,
        (ShapeRepr::Boxes(la), ShapeRepr::Boxes(rb)) => la == rb,
        _ => false,
    }
}
