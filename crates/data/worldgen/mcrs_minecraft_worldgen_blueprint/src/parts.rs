use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use mcrs_minecraft_core::Direction;

use crate::cell::{Cell, block};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hinge {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slopes {
    pub boards: [bool; 2],
    pub low_from: i32,
    pub high_from: i32,
}

impl Slopes {
    pub const BOARDED: Self = Self::boards([true, true]);
    pub const BARE: Self = Self::boards([false, false]);

    pub const fn boards(boards: [bool; 2]) -> Self {
        Slopes {
            boards,
            low_from: 0,
            high_from: 0,
        }
    }

    pub const fn from(self, low_from: i32, high_from: i32) -> Self {
        Slopes {
            boards: self.boards,
            low_from,
            high_from,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    cells: BTreeSet<[i32; 2]>,
}

impl Patch {
    fn of(min: [i32; 2], max: [i32; 2], inside: impl Fn(i32, i32) -> bool) -> Self {
        let cells = (min[0]..=max[0])
            .flat_map(|x| (min[1]..=max[1]).map(move |z| [x, z]))
            .filter(|[x, z]| inside(*x, *z))
            .collect();
        Patch { cells }
    }

    pub fn rectangle(min: [i32; 2], max: [i32; 2]) -> Self {
        Self::of(min, max, |_, _| true)
    }

    pub fn clipped_rectangle(min: [i32; 2], max: [i32; 2], cut: i32) -> Self {
        Self::of(min, max, |x, z| {
            (x - min[0]).min(max[0] - x) + (z - min[1]).min(max[1] - z) >= cut
        })
    }

    pub fn diamond(centre: [i32; 2], radius: i32) -> Self {
        let [x, z] = centre;
        Self::of(
            [x - radius, z - radius],
            [x + radius, z + radius],
            |at, to| (at - x).abs() + (to - z).abs() <= radius,
        )
    }

    pub fn added(mut self, cells: &[[i32; 2]]) -> Self {
        self.cells.extend(cells);
        self
    }

    pub fn removed(mut self, cells: &[[i32; 2]]) -> Self {
        for cell in cells {
            self.cells.remove(cell);
        }
        self
    }

    pub fn cells(&self) -> impl Iterator<Item = [i32; 2]> + '_ {
        self.cells.iter().copied()
    }
}

pub trait Coords {
    fn values(&self) -> Vec<i32>;
}

impl Coords for i32 {
    fn values(&self) -> Vec<i32> {
        vec![*self]
    }
}

impl Coords for RangeInclusive<i32> {
    fn values(&self) -> Vec<i32> {
        self.clone().collect()
    }
}

impl<T: Coords, const N: usize> Coords for [T; N] {
    fn values(&self) -> Vec<i32> {
        self.iter().flat_map(Coords::values).collect()
    }
}

pub fn top_stairs(stairs_block: &str, facing: Direction) -> Cell {
    match crate::rules::stairs(stairs_block, facing) {
        Ok(state) => Cell::Settled(crate::rules::with(&state, "half", "top")),
        Err(error) => Cell::Invalid(error),
    }
}

pub fn corner_stairs(stairs_block: &str, facing: Direction, shape: &str) -> Cell {
    block(&format!(
        "{stairs_block}[facing={},half=bottom,shape={shape},waterlogged=false]",
        facing.name()
    ))
}

pub fn fence_joined(fence: &str, sides: &[Direction]) -> Cell {
    use Direction::{East, North, South, West};
    let [east, north, south, west] = [East, North, South, West].map(|side| sides.contains(&side));
    block(&format!(
        "{fence}[east={east},north={north},south={south},waterlogged=false,west={west}]"
    ))
}

pub fn wall_joined(wall: &str, low: &[Direction], tall: &[Direction]) -> Cell {
    use Direction::{East, North, South, West};
    let [east, north, south, west] = [East, North, South, West].map(|side| {
        if tall.contains(&side) {
            "tall"
        } else if low.contains(&side) {
            "low"
        } else {
            "none"
        }
    });
    block(&format!(
        "{wall}[east={east},north={north},south={south},up=true,waterlogged=false,west={west}]"
    ))
}
