use core::num::NonZeroU32;

use crate::{Bits, PackedArray};
use mcrs_voxel::SectionPos;

#[derive(Debug)]
pub struct ColumnHeights {
    longs: Vec<u64>,
    bits: Bits,
    height: u32,
    min_y: i32,
}

impl Clone for ColumnHeights {
    fn clone(&self) -> Self {
        Self {
            longs: self.longs.clone(),
            ..*self
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.longs.clone_from(&source.longs);
        self.bits = source.bits;
        self.height = source.height;
        self.min_y = source.min_y;
    }
}

impl ColumnHeights {
    pub fn new(height: NonZeroU32, min_y: i32) -> Self {
        let bits = Bits::holding(height);
        let words = PackedArray::packed_len(bits, SectionPos::AREA);
        Self {
            longs: vec![0; words],
            bits,
            height: height.get(),
            min_y,
        }
    }

    pub fn from_raw(height: u32, min_y: i32, longs: &[i64]) -> Option<Self> {
        let mut heights = Self::new(NonZeroU32::new(height)?, min_y);
        if longs.len() != heights.longs.len() {
            return None;
        }
        heights.longs = longs.iter().map(|&long| long as u64).collect();
        Some(heights)
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn min_y(&self) -> i32 {
        self.min_y
    }

    fn max_y(&self) -> i32 {
        self.min_y + self.height as i32
    }

    #[inline]
    fn index(x: usize, z: usize) -> usize {
        debug_assert!(
            x < SectionPos::SIZE && z < SectionPos::SIZE,
            "ColumnHeights index ({x}, {z}) out of range"
        );
        (z & SectionPos::MASK) * SectionPos::SIZE + (x & SectionPos::MASK)
    }

    #[inline]
    fn slot(&self, x: usize, z: usize) -> (usize, u32, u64) {
        let index = Self::index(x, z);
        let per_long = self.bits.entries_per_long();
        let word = index / per_long;
        let shift = (index - word * per_long.get()) as u32 * self.bits.get();
        (word, shift, (1u64 << self.bits.get()) - 1)
    }

    pub fn get(&self, x: usize, z: usize) -> i32 {
        let (word, shift, mask) = self.slot(x, z);
        self.longs.get(word).map_or(self.min_y, |&long| {
            ((long >> shift) & mask) as i32 + self.min_y
        })
    }

    pub fn set(&mut self, x: usize, z: usize, y: i32) {
        debug_assert!(
            y >= self.min_y && y <= self.max_y(),
            "ColumnHeights::set y={y} outside [{min}, {max}]",
            min = self.min_y,
            max = self.max_y(),
        );
        let rel = (y - self.min_y).clamp(0, self.height as i32);
        let (word, shift, mask) = self.slot(x, z);
        if let Some(long) = self.longs.get_mut(word) {
            *long = (*long & !(mask << shift)) | ((rel as u64) << shift);
        }
    }

    pub fn raise_to(&mut self, other: &Self) {
        for z in 0..SectionPos::SIZE {
            for x in 0..SectionPos::SIZE {
                let candidate = other.get(x, z);
                if candidate == other.min_y() {
                    continue;
                }
                let candidate = candidate.clamp(self.min_y(), self.max_y());
                if candidate > self.get(x, z) {
                    self.set(x, z, candidate);
                }
            }
        }
    }

    pub fn raw_longs(&self) -> &[u64] {
        &self.longs
    }

    pub fn bits(&self) -> u32 {
        self.bits.get()
    }
}
