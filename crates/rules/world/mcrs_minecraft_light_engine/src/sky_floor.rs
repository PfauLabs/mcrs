use mcrs_voxel::SectionPos;

use crate::level::BlockColumn;

#[derive(Clone, Debug)]
pub(crate) struct SkyFloor {
    lowest_source_y: Box<[i32; SectionPos::AREA]>,
}

impl SkyFloor {
    pub const NO_SOURCES: i32 = i32::MAX;

    pub(crate) fn new(default_y: i32) -> Self {
        Self {
            lowest_source_y: Box::new([default_y; SectionPos::AREA]),
        }
    }

    fn index(column: BlockColumn) -> usize {
        ((column.x as usize) & SectionPos::MASK)
            | (((column.z as usize) & SectionPos::MASK) << SectionPos::BITS)
    }

    pub fn get(&self, column: BlockColumn) -> i32 {
        self.lowest_source_y
            .get(Self::index(column))
            .copied()
            .unwrap_or(Self::NO_SOURCES)
    }

    pub fn is_source(&self, x: i32, y: i32, z: i32) -> bool {
        y >= self.get(BlockColumn { x, z })
    }

    pub(crate) fn set(&mut self, column: BlockColumn, y: i32) {
        if let Some(floor) = self.lowest_source_y.get_mut(Self::index(column)) {
            *floor = y;
        }
    }
}
