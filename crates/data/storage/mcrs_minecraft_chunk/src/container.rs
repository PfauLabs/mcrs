use crate::{Bits, PackedArray, RemapError};
use mcrs_voxel::{LocalPos, SectionPos};
use rustc_hash::FxHashMap;
use std::hash::Hash;
use std::num::NonZeroU16;

pub type AbstractCube<T, const DIM: usize> = [[[T; DIM]; DIM]; DIM];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaletteEntry<V> {
    pub value: V,
    pub count: NonZeroU16,
}

impl<V> PaletteEntry<V> {
    const fn first(value: V) -> Self {
        Self {
            value,
            count: NonZeroU16::MIN,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeterogeneousPaletteData<V: Hash + Eq + Copy, const DIM: usize> {
    cube: AbstractCube<V, DIM>,
    entries: Vec<PaletteEntry<V>>,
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

    pub fn entries(&self) -> &[PaletteEntry<V>] {
        &self.entries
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

    fn release(&mut self, value: &V, index: usize) -> bool {
        let Some((entry, after)) = self
            .entries
            .get_mut(index..)
            .and_then(<[_]>::split_first_mut)
        else {
            return false;
        };
        if let Some(remaining) = NonZeroU16::new(entry.count.get() - 1) {
            entry.count = remaining;
            return false;
        }
        if let Some(last) = after.last_mut() {
            std::mem::swap(entry, last);
            self.index.insert(entry.value, index);
        }
        self.entries.pop();
        self.index.remove(value);
        true
    }

    fn acquire(&mut self, value: V) -> usize {
        if let Some(index) = self.palette_index(&value) {
            self.acquire_at(index);
            index
        } else {
            let index = self.entries.len();
            self.entries.push(PaletteEntry::first(value));
            self.index.insert(value, index);
            index
        }
    }

    fn acquire_at(&mut self, index: usize) {
        Self::bump(&mut self.entries, index, 1);
    }

    fn bump(entries: &mut [PaletteEntry<V>], index: usize, by: u16) {
        let () = Self::CELLS_FIT_U16;
        if let Some(entry) = entries.get_mut(index)
            && let Some(next) = entry.count.checked_add(by)
        {
            entry.count = next;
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
            bits.get() >= PackedArray::bits_for(self.entries.len()),
            "{} bits do not index a palette of {} entries",
            bits.get(),
            self.entries.len()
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
        match self.entries.as_slice() {
            &[only] => Some(only.value),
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
        let value = PaletteEntry {
            value,
            count: value_count,
        };
        let original = PaletteEntry {
            value: original,
            count: original_count,
        };
        let entries = if value_is_first {
            vec![value, original]
        } else {
            vec![original, value]
        };
        let index: FxHashMap<V, usize> = entries
            .iter()
            .enumerate()
            .map(|(i, entry)| (entry.value, i))
            .collect();
        Self::Heterogeneous(Box::new(HeterogeneousPaletteData {
            cube: *cube,
            entries,
            index,
        }))
    }

    #[expect(
        clippy::boxed_local,
        reason = "callers fill the cube in place on the heap, not on the stack"
    )]
    pub fn from_cube(cube: Box<AbstractCube<V, DIM>>) -> Self {
        let mut entries: Vec<PaletteEntry<V>> = Vec::new();
        let mut index: FxHashMap<V, usize> = FxHashMap::default();

        let mut last: Option<(V, usize)> = None;
        for row in cube.as_flattened() {
            if let Some((prev, idx)) = last
                && *row == [prev; DIM]
            {
                HeterogeneousPaletteData::<V, DIM>::bump(&mut entries, idx, DIM as u16);
                continue;
            }
            for val in row {
                if let Some((prev, idx)) = last
                    && prev == *val
                {
                    HeterogeneousPaletteData::<V, DIM>::bump(&mut entries, idx, 1);
                    continue;
                }
                let idx = if let Some(&idx) = index.get(val) {
                    HeterogeneousPaletteData::<V, DIM>::bump(&mut entries, idx, 1);
                    idx
                } else {
                    let idx = entries.len();
                    index.insert(*val, idx);
                    entries.push(PaletteEntry::first(*val));
                    idx
                };
                last = Some((*val, idx));
            }
        }

        if let &[only] = entries.as_slice() {
            return Self::Homogeneous(only.value);
        }
        Self::Heterogeneous(Box::new(HeterogeneousPaletteData {
            cube: *cube,
            entries,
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

    pub fn from_indices(bits: Bits, words: &[i64], palette: &[V]) -> Result<Self, RemapError>
    where
        V: Default,
    {
        if bits.get() > u16::BITS {
            return Err(RemapError::Width(bits.get()));
        }
        let packed = PackedArray::new(bits, words, Self::VOLUME)?;
        if let Some(index) = packed.first_entry_past(palette.len()) {
            return Err(RemapError::PaletteIndex(index));
        }
        let mut cube = Box::new([[[V::default(); DIM]; DIM]; DIM]);
        packed.remap_into(palette, cube.as_flattened_mut().as_flattened_mut())?;
        Ok(Self::from_cube(cube))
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

    pub fn for_each_counted(&self, mut f: impl FnMut(V, u16)) {
        match self {
            Self::Homogeneous(value) => f(*value, Self::VOLUME as u16),
            Self::Heterogeneous(data) => {
                for entry in data.entries() {
                    f(entry.value, entry.count.get());
                }
            }
        }
    }

    pub fn map<W: Hash + Eq + Copy, F: Fn(V) -> W>(&self, f: F) -> PalettedContainer<W, DIM> {
        match self {
            Self::Homogeneous(value) => PalettedContainer::Homogeneous(f(*value)),
            Self::Heterogeneous(data) => {
                let entries: Vec<PaletteEntry<W>> = data
                    .entries
                    .iter()
                    .map(|entry| PaletteEntry {
                        value: f(entry.value),
                        count: entry.count,
                    })
                    .collect();
                let index: FxHashMap<W, usize> = entries
                    .iter()
                    .enumerate()
                    .map(|(i, entry)| (entry.value, i))
                    .collect();
                let mut last: Option<(V, W)> = None;
                let mut mapped = |cell: V| match last {
                    Some((value, mapped)) if value == cell => mapped,
                    _ => {
                        let value = f(cell);
                        last = Some((cell, value));
                        value
                    }
                };
                let cube = Box::new(data.cube.map(|plane| plane.map(|row| row.map(&mut mapped))));
                if index.len() != entries.len() {
                    return PalettedContainer::from_cube(cube);
                }
                PalettedContainer::Heterogeneous(Box::new(HeterogeneousPaletteData {
                    cube: *cube,
                    entries,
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
