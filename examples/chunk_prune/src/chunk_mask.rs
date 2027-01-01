use std::cmp::Ordering;

use mcrs_voxel::{ColumnPos, RegionPos};

const SIDE: i32 = RegionPos::SIZE as i32;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChunkMask {
    rows: [u32; RegionPos::SIZE],
}

impl ChunkMask {
    pub const FULL: Self = Self {
        rows: [u32::MAX; RegionPos::SIZE],
    };

    pub fn insert(&mut self, pos: ColumnPos) {
        if let Some(row) = self.rows.get_mut(RegionPos::local_z(pos) as usize) {
            *row |= 1 << RegionPos::local_x(pos);
        }
    }

    pub fn contains(&self, pos: ColumnPos) -> bool {
        self.row(RegionPos::local_z(pos)) >> RegionPos::local_x(pos) & 1 == 1
    }

    pub fn without(mut self, other: &Self) -> Self {
        for (row, other) in self.rows.iter_mut().zip(&other.rows) {
            *row &= !other;
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.rows == [0; RegionPos::SIZE]
    }

    pub fn count(&self) -> u64 {
        self.rows
            .iter()
            .map(|row| u64::from(row.count_ones()))
            .sum()
    }

    fn row(&self, z: i32) -> u32 {
        self.rows.get(z as usize).copied().unwrap_or(0)
    }
}

impl FromIterator<ColumnPos> for ChunkMask {
    fn from_iter<T: IntoIterator<Item = ColumnPos>>(positions: T) -> Self {
        let mut mask = Self::default();
        for pos in positions {
            mask.insert(pos);
        }
        mask
    }
}

pub fn within_radius<'a>(
    target: RegionPos,
    radius: u8,
    kept: impl Fn(RegionPos) -> Option<&'a ChunkMask>,
) -> ChunkMask {
    let radius = i32::from(radius);
    let regions = (radius + SIDE - 1) / SIDE;
    let mut near = ChunkMask::default();
    for z in -radius..SIDE + radius {
        let spread = (-regions..=regions).fold(0, |spread, offset| {
            let region = RegionPos::new(
                target.x.wrapping_add(offset),
                target.z.wrapping_add(z >> RegionPos::BITS),
            );
            let row = kept(region).map_or(0, |mask| mask.row(z & RegionPos::MASK as i32));
            spread | spread_row(row, offset * SIDE, radius)
        });
        let first = (z - radius).max(0) as usize;
        let last = (z + radius).min(SIDE - 1) as usize;
        for row in near.rows.get_mut(first..=last).unwrap_or_default() {
            *row |= spread;
        }
    }
    near
}

fn spread_row(row: u32, offset: i32, radius: i32) -> u32 {
    let Some(highest) = row.checked_ilog2() else {
        return 0;
    };
    match offset.cmp(&0) {
        Ordering::Equal => {
            (0..=radius.min(SIDE - 1)).fold(0, |spread, step| spread | row << step | row >> step)
        }
        Ordering::Less => {
            let last = highest as i32 + offset + radius;
            if last < 0 {
                0
            } else {
                u32::MAX >> (SIDE - 1 - last.min(SIDE - 1))
            }
        }
        Ordering::Greater => {
            let first = row.trailing_zeros() as i32 + offset - radius;
            if first >= SIDE {
                0
            } else {
                u32::MAX << first.max(0)
            }
        }
    }
}
