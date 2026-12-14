use crate::{Bits, PackedArray};
use mcrs_voxel::{LocalPos, SectionPos};
use rustc_hash::FxHashMap;
use std::hash::Hash;
use std::num::NonZeroU16;

pub type AbstractCube<T, const DIM: usize> = [[[T; DIM]; DIM]; DIM];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeterogeneousPaletteData<V: Hash + Eq + Copy, const DIM: usize> {
    cube: AbstractCube<V, DIM>,
    palette: Vec<V>,
    counts: Vec<NonZeroU16>,
    index: FxHashMap<V, usize>,
}

impl<V: Hash + Eq + Copy, const DIM: usize> HeterogeneousPaletteData<V, DIM> {
    const CELLS_FIT_U16: () = assert!(
        DIM * DIM * DIM <= u16::MAX as usize,
        "a palette count of at most DIM^3 cells fits a u16"
    );

    pub fn cube(&self) -> &AbstractCube<V, DIM> {
        &self.cube
    }

    pub fn palette(&self) -> &[V] {
        &self.palette
    }

    pub fn counts(&self) -> &[NonZeroU16] {
        &self.counts
    }

    fn get(&self, x: usize, y: usize, z: usize) -> Option<V> {
        self.cube.get(y)?.get(z)?.get(x).copied()
    }

    fn cell_mut(&mut self, x: usize, y: usize, z: usize) -> Option<&mut V> {
        self.cube.get_mut(y)?.get_mut(z)?.get_mut(x)
    }

    #[inline]
    fn palette_index(&self, value: &V) -> Option<usize> {
        self.index.get(value).copied()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "get_mut checked the index, and palette and counts have the same length"
    )]
    fn release(&mut self, value: &V, index: usize) -> bool {
        let Some(count) = self.counts.get_mut(index) else {
            return false;
        };
        if let Some(remaining) = NonZeroU16::new(count.get() - 1) {
            *count = remaining;
            return false;
        }
        self.index.remove(value);
        self.palette.swap_remove(index);
        self.counts.swap_remove(index);
        if let Some(&moved) = self.palette.get(index) {
            self.index.insert(moved, index);
        }
        true
    }

    fn acquire(&mut self, value: V) -> usize {
        if let Some(index) = self.palette_index(&value) {
            self.acquire_at(index);
            index
        } else {
            let index = self.palette.len();
            self.palette.push(value);
            self.counts.push(NonZeroU16::MIN);
            self.index.insert(value, index);
            index
        }
    }

    fn acquire_at(&mut self, index: usize) {
        Self::bump(&mut self.counts, index, 1);
    }

    fn bump(counts: &mut [NonZeroU16], index: usize, by: u16) {
        let () = Self::CELLS_FIT_U16;
        if let Some(count) = counts.get_mut(index)
            && let Some(next) = count.checked_add(by)
        {
            *count = next;
        }
    }

    fn set(&mut self, x: usize, y: usize, z: usize, value: V) -> Option<V> {
        let original = std::mem::replace(self.cell_mut(x, y, z)?, value);
        if let Some(index) = self.palette_index(&original) {
            self.release(&original, index);
        }
        self.acquire(value);
        Some(original)
    }

    #[inline(always)]
    fn fill_cell(
        &mut self,
        x: usize,
        y: usize,
        z: usize,
        value: V,
        orig_memo: &mut Option<(V, usize)>,
        value_idx: &mut Option<usize>,
    ) {
        let Some(cell) = self.cell_mut(x, y, z) else {
            return;
        };
        let original = std::mem::replace(cell, value);
        if original == value {
            if let Some(index) = self.palette_index(&original) {
                self.release(&original, index);
            }
            self.acquire(value);
            *orig_memo = None;
            *value_idx = None;
            return;
        }
        let original_index = match *orig_memo {
            Some((o, idx)) if o == original => Some(idx),
            _ => self.palette_index(&original),
        };
        if let Some(original_index) = original_index {
            *orig_memo = Some((original, original_index));
            if self.release(&original, original_index) {
                *orig_memo = None;
                *value_idx = None;
            }
        }
        match *value_idx {
            Some(vi) => self.acquire_at(vi),
            None => *value_idx = Some(self.acquire(value)),
        }
    }

    pub fn packed_indices(&self, bits: Bits) -> Box<[i64]> {
        self.packed_index_words(bits).collect()
    }

    pub fn packed_index_words(&self, bits: Bits) -> impl Iterator<Item = i64> + '_ {
        debug_assert!(
            bits.get() >= PackedArray::bits_for(self.counts.len()),
            "{} bits do not index a palette of {} entries",
            bits.get(),
            self.counts.len()
        );
        debug_assert!(bits.get() <= 15, "a palette index is at most 15 bits wide");

        let cells = self.cube.as_flattened().as_flattened();
        let mut last: Option<(V, u32)> = None;
        PackedArray::pack_words(bits, cells, move |key| {
            if let Some((value, index)) = last
                && value == *key
            {
                return index;
            }
            let index = self.palette_index(key).map_or(0, |index| index as u32);
            last = Some((*key, index));
            index
        })
    }

    fn sole_value(&self) -> Option<V> {
        match self.palette.as_slice() {
            &[only] => Some(only),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PalettedContainer<V: Hash + Eq + Copy, const DIM: usize> {
    Homogeneous(V),
    Heterogeneous(Box<HeterogeneousPaletteData<V, DIM>>),
}

impl<V: Hash + Eq + Copy, const DIM: usize> PalettedContainer<V, DIM> {
    pub const SIZE: usize = DIM;
    pub const VOLUME: usize = DIM * DIM * DIM;

    fn from_split_cube(
        cube: &AbstractCube<V, DIM>,
        original: V,
        value: V,
        value_count: usize,
        value_is_first: bool,
    ) -> Self {
        let () = HeterogeneousPaletteData::<V, DIM>::CELLS_FIT_U16;
        let original_count = Self::VOLUME - value_count;
        let Some((value_count, original_count)) =
            NonZeroU16::new(value_count as u16).zip(NonZeroU16::new(original_count as u16))
        else {
            return Self::from_cube(Box::new(*cube));
        };
        let (palette, counts) = if value_is_first {
            (vec![value, original], vec![value_count, original_count])
        } else {
            (vec![original, value], vec![original_count, value_count])
        };
        let index: FxHashMap<V, usize> = palette.iter().enumerate().map(|(i, v)| (*v, i)).collect();
        Self::Heterogeneous(Box::new(HeterogeneousPaletteData {
            cube: *cube,
            palette,
            counts,
            index,
        }))
    }

    #[expect(
        clippy::boxed_local,
        reason = "callers fill the cube in place on the heap, not on the stack"
    )]
    pub fn from_cube(cube: Box<AbstractCube<V, DIM>>) -> Self {
        let mut palette: Vec<V> = Vec::new();
        let mut counts: Vec<NonZeroU16> = Vec::new();
        let mut index: FxHashMap<V, usize> = FxHashMap::default();

        let mut last: Option<(V, usize)> = None;
        for row in cube.as_flattened() {
            if let Some((prev, idx)) = last
                && *row == [prev; DIM]
            {
                HeterogeneousPaletteData::<V, DIM>::bump(&mut counts, idx, DIM as u16);
                continue;
            }
            for val in row {
                if let Some((prev, idx)) = last
                    && prev == *val
                {
                    HeterogeneousPaletteData::<V, DIM>::bump(&mut counts, idx, 1);
                    continue;
                }
                let idx = if let Some(&idx) = index.get(val) {
                    HeterogeneousPaletteData::<V, DIM>::bump(&mut counts, idx, 1);
                    idx
                } else {
                    let idx = palette.len();
                    index.insert(*val, idx);
                    palette.push(*val);
                    counts.push(NonZeroU16::MIN);
                    idx
                };
                last = Some((*val, idx));
            }
        }

        if let &[only] = palette.as_slice() {
            return Self::Homogeneous(only);
        }
        Self::Heterogeneous(Box::new(HeterogeneousPaletteData {
            cube: *cube,
            palette,
            counts,
            index,
        }))
    }

    pub fn from_cells(cells: &[V]) -> Option<Self> {
        let (rows, []) = cells.as_chunks::<DIM>() else {
            return None;
        };
        let (planes, []) = rows.as_chunks::<DIM>() else {
            return None;
        };
        let ([cube], []) = planes.as_chunks::<DIM>() else {
            return None;
        };
        Some(Self::from_cube(Box::new(*cube)))
    }

    pub fn get(&self, x: usize, y: usize, z: usize) -> Option<V> {
        match self {
            Self::Homogeneous(value) => (x < DIM && y < DIM && z < DIM).then_some(*value),
            Self::Heterogeneous(data) => data.get(x, y, z),
        }
    }

    pub fn set(&mut self, x: usize, y: usize, z: usize, value: V) -> Option<V> {
        match self {
            Self::Homogeneous(original) => {
                let original = *original;
                if value == original {
                    return (x < DIM && y < DIM && z < DIM).then_some(original);
                }
                let mut cube = Box::new([[[original; DIM]; DIM]; DIM]);
                *cube.get_mut(y)?.get_mut(z)?.get_mut(x)? = value;
                *self =
                    Self::from_split_cube(&cube, original, value, 1, x == 0 && y == 0 && z == 0);
                Some(original)
            }
            Self::Heterogeneous(data) => {
                let original = data.set(x, y, z, value)?;
                if let Some(only) = data.sole_value() {
                    *self = Self::Homogeneous(only);
                }
                Some(original)
            }
        }
    }

    #[cfg_attr(
        mcrs_lint,
        expect(
            mcrs::too_many_arguments,
            reason = "the lower and upper bound of the box on each axis, then the value to fill it with"
        )
    )]
    pub fn fill_box(
        &mut self,
        x0: usize,
        x1: usize,
        y0: usize,
        y1: usize,
        z0: usize,
        z1: usize,
        value: V,
    ) {
        let (x1, y1, z1) = (x1.min(DIM), y1.min(DIM), z1.min(DIM));
        if x0 >= x1 || y0 >= y1 || z0 >= z1 {
            return;
        }
        match self {
            Self::Homogeneous(original) => {
                let original = *original;
                if value == original {
                    return;
                }
                let filled = (x1 - x0) * (y1 - y0) * (z1 - z0);
                if filled == Self::VOLUME {
                    *self = Self::Homogeneous(value);
                    return;
                }
                let mut cube = Box::new([[[original; DIM]; DIM]; DIM]);
                for plane in cube.get_mut(y0..y1).into_iter().flatten() {
                    for row in plane.get_mut(z0..z1).into_iter().flatten() {
                        if let Some(cells) = row.get_mut(x0..x1) {
                            cells.fill(value);
                        }
                    }
                }
                *self = Self::from_split_cube(
                    &cube,
                    original,
                    value,
                    filled,
                    x0 == 0 && y0 == 0 && z0 == 0,
                );
            }
            Self::Heterogeneous(data) => {
                let mut orig_memo: Option<(V, usize)> = None;
                let mut value_idx: Option<usize> = None;
                for y in y0..y1 {
                    for z in z0..z1 {
                        for x in x0..x1 {
                            data.fill_cell(x, y, z, value, &mut orig_memo, &mut value_idx);
                        }
                    }
                }
                if let Some(only) = data.sole_value() {
                    *self = Self::Homogeneous(only);
                }
            }
        }
    }

    pub fn for_each<F>(&self, mut f: F)
    where
        F: FnMut(V),
    {
        match self {
            Self::Homogeneous(registry_id) => {
                for _ in 0..Self::VOLUME {
                    f(*registry_id);
                }
            }
            Self::Heterogeneous(data) => {
                data.cube
                    .as_flattened()
                    .as_flattened()
                    .iter()
                    .for_each(|value| {
                        f(*value);
                    });
            }
        }
    }

    pub fn map<W: Hash + Eq + Copy, F: Fn(V) -> W>(&self, f: F) -> PalettedContainer<W, DIM> {
        match self {
            Self::Homogeneous(value) => PalettedContainer::Homogeneous(f(*value)),
            Self::Heterogeneous(data) => {
                let palette: Vec<W> = data.palette.iter().map(|value| f(*value)).collect();
                let index: FxHashMap<W, usize> =
                    palette.iter().enumerate().map(|(i, v)| (*v, i)).collect();
                let cube = Box::new(data.cube.map(|plane| plane.map(|row| row.map(&f))));
                if index.len() != palette.len() {
                    return PalettedContainer::from_cube(cube);
                }
                PalettedContainer::Heterogeneous(Box::new(HeterogeneousPaletteData {
                    cube: *cube,
                    palette,
                    counts: data.counts.clone(),
                    index,
                }))
            }
        }
    }
}

impl<V: Hash + Eq + Copy> PalettedContainer<V, { SectionPos::SIZE }> {
    pub fn get_local(&self, pos: LocalPos) -> V {
        match self {
            Self::Homogeneous(value) => *value,
            Self::Heterogeneous(data) => {
                let [[[corner, ..], ..], ..] = &data.cube;
                data.get(pos.x().into(), pos.y().into(), pos.z().into())
                    .unwrap_or(*corner)
            }
        }
    }

    pub fn set_local(&mut self, pos: LocalPos, value: V) -> V {
        self.set(pos.x().into(), pos.y().into(), pos.z().into(), value)
            .unwrap_or(value)
    }
}

impl<V: Default + Hash + Eq + Copy, const DIM: usize> Default for PalettedContainer<V, DIM> {
    fn default() -> Self {
        Self::Homogeneous(V::default())
    }
}
