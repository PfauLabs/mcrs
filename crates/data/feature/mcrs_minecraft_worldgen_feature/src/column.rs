use mcrs_minecraft_chunk::VoxelId;
use mcrs_voxel::BlockPos;

use crate::placer::{Site, WorldGenVolume};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    pub floor: Option<i32>,
    pub ceiling: Option<i32>,
}

impl Column {
    pub fn height(&self) -> Option<i32> {
        match (self.floor, self.ceiling) {
            (Some(floor), Some(ceiling)) => Some(ceiling - floor - 1),
            _ => None,
        }
    }
}

pub fn scan_column<W: WorldGenVolume, R>(
    site: &mut Site<'_, W, R>,
    pos: BlockPos,
    search_range: i32,
    inside: impl Fn(VoxelId) -> bool,
    edge: impl Fn(VoxelId) -> bool,
) -> Option<Column> {
    if !inside(site.get(pos)) {
        return None;
    }
    let mut scan = |direction: i32| {
        let mut y = pos.y;
        let mut step = 1;
        while step < search_range && inside(site.get(BlockPos::new(pos.x, y, pos.z))) {
            y += direction;
            step += 1;
        }
        edge(site.get(BlockPos::new(pos.x, y, pos.z))).then_some(y)
    };
    Some(Column {
        ceiling: scan(1),
        floor: scan(-1),
    })
}
