use core::num::NonZeroU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChunkKey {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellIndex(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaf {
    Size(NonZeroU32),
    Whole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeafSize {
    pub x: Leaf,
    pub y: Leaf,
    pub z: Leaf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxPartition {
    leaf: LeafSize,
    cells: NonZeroU32,
    grid: Grid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Grid {
    x: NonZeroU32,
    y: NonZeroU32,
    z: NonZeroU32,
}

impl BoxPartition {
    #[must_use]
    pub fn new(leaf: LeafSize, cells: NonZeroU32) -> Self {
        let sized = [leaf.x, leaf.z, leaf.y].map(|axis| matches!(axis, Leaf::Size(_)));
        let mut axes_left = sized.iter().filter(|sized| **sized).count();
        let mut remaining = cells;
        let mut extents = [NonZeroU32::MIN; 3];
        for (extent, sized) in extents.iter_mut().zip(sized) {
            if !sized {
                continue;
            }
            let extent_here = if axes_left <= 1 {
                remaining
            } else {
                smallest_root_divisor(remaining, axes_left)
            };
            *extent = extent_here;
            remaining = remaining.div_ceil(extent_here);
            axes_left = axes_left.saturating_sub(1);
        }
        let [x, z, y] = extents;
        let cells = if x.get().saturating_mul(y.get()).saturating_mul(z.get()) == cells.get() {
            cells
        } else {
            NonZeroU32::MIN
        };
        Self {
            leaf,
            cells,
            grid: Grid { x, y, z },
        }
    }

    #[must_use]
    pub fn cells(&self) -> NonZeroU32 {
        self.cells
    }

    #[must_use]
    pub fn owner(&self, key: ChunkKey) -> CellIndex {
        self.owner_of_box(self.box_of(key))
    }

    #[must_use]
    pub fn reaches(&self, index: CellIndex, key: ChunkKey, reach: u32) -> bool {
        let reach = i32::try_from(reach).unwrap_or(i32::MAX);
        let low = self.box_of(ChunkKey {
            x: key.x.saturating_sub(reach),
            y: key.y.saturating_sub(reach),
            z: key.z.saturating_sub(reach),
        });
        let high = self.box_of(ChunkKey {
            x: key.x.saturating_add(reach),
            y: key.y.saturating_add(reach),
            z: key.z.saturating_add(reach),
        });
        let span = |low: i32, high: i32, extent: NonZeroU32| {
            let count = i64::from(high) - i64::from(low) + 1;
            low..=low
                .saturating_add(i32::try_from(count.min(i64::from(extent.get()))).unwrap_or(1) - 1)
        };
        span(low.x, high.x, self.grid.x).any(|x| {
            span(low.y, high.y, self.grid.y).any(|y| {
                span(low.z, high.z, self.grid.z)
                    .any(|z| self.owner_of_box(ChunkKey { x, y, z }) == index)
            })
        })
    }

    fn box_of(&self, key: ChunkKey) -> ChunkKey {
        ChunkKey {
            x: box_coordinate(key.x, self.leaf.x),
            y: box_coordinate(key.y, self.leaf.y),
            z: box_coordinate(key.z, self.leaf.z),
        }
    }

    fn owner_of_box(&self, boxed: ChunkKey) -> CellIndex {
        let x = along(boxed.x, self.grid.x);
        let z = along(boxed.z, self.grid.z);
        let y = along(boxed.y, self.grid.y);
        CellIndex(x + self.grid.x.get() * (z + self.grid.z.get() * y))
    }
}

fn along(coordinate: i32, extent: NonZeroU32) -> u32 {
    let offset = coordinate.unsigned_abs() % extent;
    if coordinate >= 0 {
        offset
    } else {
        (extent.get() - offset) % extent
    }
}

fn floor_div_by(value: i32, divisor: NonZeroU32) -> i32 {
    if value >= 0 {
        (value.cast_unsigned() / divisor).cast_signed()
    } else {
        !((!value).cast_unsigned() / divisor).cast_signed()
    }
}

fn box_coordinate(coordinate: i32, leaf: Leaf) -> i32 {
    match leaf {
        Leaf::Size(size) => floor_div_by(coordinate, size),
        Leaf::Whole => 0,
    }
}

fn smallest_root_divisor(count: NonZeroU32, axes: usize) -> NonZeroU32 {
    let axes = u32::try_from(axes).unwrap_or(1);
    (1..=count.get())
        .filter_map(NonZeroU32::new)
        .find(|divisor| {
            count.get().is_multiple_of(divisor.get())
                && divisor
                    .get()
                    .checked_pow(axes)
                    .is_none_or(|power| power >= count.get())
        })
        .unwrap_or(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(cells: u32) -> BoxPartition {
        let size = Leaf::Size(NonZeroU32::new(32).unwrap());
        BoxPartition::new(
            LeafSize {
                x: size,
                y: Leaf::Whole,
                z: size,
            },
            NonZeroU32::new(cells).unwrap(),
        )
    }

    fn key(x: i32, z: i32) -> ChunkKey {
        ChunkKey { x, y: 0, z }
    }

    #[test]
    fn floor_division_rounds_toward_negative_infinity() {
        let cases: [(i32, u32, i32); 12] = [
            (0, 16, 0),
            (15, 16, 0),
            (16, 16, 1),
            (-1, 16, -1),
            (-16, 16, -1),
            (-17, 16, -2),
            (7, 1, 7),
            (-7, 1, -7),
            (i32::MIN, 16, -(1 << 27)),
            (i32::MIN, 1, i32::MIN),
            (i32::MAX, 1, i32::MAX),
            (-5, 3_000_000_000, -1),
        ];
        for (value, divisor, quotient) in cases {
            let divisor = NonZeroU32::new(divisor).unwrap();
            assert_eq!(floor_div_by(value, divisor), quotient, "{value}/{divisor}");
        }
    }

    #[test]
    fn the_four_boxes_at_a_corner_belong_to_four_cells() {
        let partition = columns(4);
        let mut owners: Vec<CellIndex> = [key(-1, -1), key(0, -1), key(-1, 0), key(0, 0)]
            .into_iter()
            .map(|key| partition.owner(key))
            .collect();
        owners.sort_unstable();
        owners.dedup();
        assert_eq!(owners.len(), 4);
        assert_eq!(partition.owner(key(0, 0)), partition.owner(key(31, 31)));
        assert_eq!(partition.owner(key(0, 0)), partition.owner(key(64, 64)));
    }

    #[test]
    fn a_cell_reaches_a_chunk_only_within_the_reach_of_its_boxes() {
        let partition = columns(2);
        let west = partition.owner(key(-1, 0));
        assert_ne!(west, partition.owner(key(0, 0)));
        assert!(partition.reaches(west, key(2, 5), 3));
        assert!(!partition.reaches(west, key(3, 5), 2));
        assert!(partition.reaches(west, key(-20, 5), 0));
    }

    #[test]
    fn a_world_with_nothing_to_divide_has_one_owner() {
        let partition = BoxPartition::new(
            LeafSize {
                x: Leaf::Whole,
                y: Leaf::Whole,
                z: Leaf::Whole,
            },
            NonZeroU32::new(3).unwrap(),
        );
        assert_eq!(partition.cells().get(), 1);
        assert_eq!(partition.owner(key(500, -500)), CellIndex(0));
    }
}
