use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use mcrs_minecraft_chunk::{PalettedContainer, VoxelId};
use mcrs_minecraft_core::Direction;
use mcrs_voxel::{BlockPos, SectionPos};

use crate::block::LightRegistry;
use crate::field_area::FieldArea;
use crate::level::SECTION_WIDTH;
use crate::world::SectionBlocks;
use mcrs_minecraft_chunk::LightStorage;
use mcrs_minecraft_core::LightLevel;
use mcrs_minecraft_volume::{SectionBox, Unavailable};
use mcrs_minecraft_volume_paletted::Snapshot;
use mcrs_voxel::LocalPos;

pub type CellIndex = u32;

pub fn block_in(section: SectionPos, local: LocalPos) -> BlockPos {
    BlockPos::new(
        section.x * SECTION_WIDTH + i32::from(local.x()),
        section.y * SECTION_WIDTH + i32::from(local.y()),
        section.z * SECTION_WIDTH + i32::from(local.z()),
    )
}

pub(crate) const LOCAL_BITS: u32 = 3 * SectionPos::BITS as u32;
pub(crate) const LOCAL_MASK: u32 = (1 << LOCAL_BITS) - 1;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FieldLayout {
    area: FieldArea,
}

impl FieldLayout {
    pub fn new(area: FieldArea) -> Self {
        Self { area }
    }

    pub fn area(&self) -> FieldArea {
        self.area
    }

    fn dim_x(&self) -> i32 {
        self.area.max.x - self.area.min.x + 1
    }

    fn dim_y(&self) -> i32 {
        self.area.max.y - self.area.min.y + 1
    }

    fn dim_z(&self) -> i32 {
        self.area.max.z - self.area.min.z + 1
    }

    pub fn section_count(&self) -> usize {
        (self.dim_x() * self.dim_y() * self.dim_z()) as usize
    }

    pub fn column_count(&self) -> usize {
        (self.dim_x() * self.dim_z()) as usize
    }

    pub fn column_index(&self, section_index: usize) -> usize {
        section_index % self.column_count()
    }

    pub fn column_step(&self, column_index: usize, dx: i32, dz: i32) -> Option<usize> {
        let x = (column_index as i32 % self.dim_x()) + dx;
        let z = (column_index as i32 / self.dim_x()) + dz;
        (x >= 0 && x < self.dim_x() && z >= 0 && z < self.dim_z())
            .then(|| (z * self.dim_x() + x) as usize)
    }

    pub(crate) fn section_neighbour(&self, section_index: usize, dir: Direction) -> Option<usize> {
        let columns = self.column_count();
        let (coord, dim, stride) = match dir as usize >> 1 {
            0 => (section_index / columns, self.dim_y(), columns),
            1 => (
                (section_index / self.dim_x() as usize) % self.dim_z() as usize,
                self.dim_z(),
                self.dim_x() as usize,
            ),
            _ => (section_index % self.dim_x() as usize, self.dim_x(), 1),
        };
        if dir as usize & 1 == 1 {
            (coord + 1 < dim as usize).then(|| section_index + stride)
        } else {
            (coord > 0).then(|| section_index - stride)
        }
    }

    pub fn cell_count(&self) -> usize {
        self.section_count() * LocalPos::COUNT
    }

    pub fn sections(&self) -> impl Iterator<Item = (usize, SectionPos)> + '_ {
        (0..self.section_count()).map(move |i| (i, self.section_pos(i)))
    }

    pub fn section_pos(&self, section_index: usize) -> SectionPos {
        let i = section_index as i32;
        let sx = i % self.dim_x();
        let sz = (i / self.dim_x()) % self.dim_z();
        let sy = i / (self.dim_x() * self.dim_z());
        SectionPos::new(
            self.area.min.x + sx,
            self.area.min.y + sy,
            self.area.min.z + sz,
        )
    }

    pub fn section_box(&self) -> SectionBox {
        SectionBox {
            min: self.area.min,
            max: self.area.max,
        }
    }

    #[inline]
    pub fn section_base(&self, section_index: usize) -> CellIndex {
        (section_index as CellIndex) << LOCAL_BITS
    }
}

pub struct BlockSnapshot {
    sections: Vec<SectionSource>,
}

pub enum SectionSource {
    Loaded(Arc<SectionBlocks>),
    Open(VoxelId),
    Absent(VoxelId),
}

impl SectionSource {
    #[inline]
    pub fn block_at(&self, local: LocalPos) -> VoxelId {
        match self {
            SectionSource::Loaded(blocks) => blocks.get(local).into(),
            SectionSource::Open(block) | SectionSource::Absent(block) => *block,
        }
    }

    pub fn emits_light(&self, registry: &LightRegistry) -> bool {
        let emits = |block: VoxelId| !registry.emission(block).is_zero();
        match self {
            SectionSource::Loaded(blocks) => match &blocks.0 {
                PalettedContainer::Homogeneous(block) => emits((*block).into()),
                PalettedContainer::Heterogeneous(data) => {
                    data.entries().iter().any(|entry| emits(entry.value.into()))
                }
            },
            SectionSource::Open(block) | SectionSource::Absent(block) => emits(*block),
        }
    }

    pub fn uniform_block(&self) -> Option<VoxelId> {
        match self {
            SectionSource::Loaded(blocks) => match &blocks.0 {
                PalettedContainer::Homogeneous(block) => Some((*block).into()),
                PalettedContainer::Heterogeneous(_) => None,
            },
            SectionSource::Open(block) | SectionSource::Absent(block) => Some(*block),
        }
    }
}

impl BlockSnapshot {
    pub fn new(layout: &FieldLayout, sections: Vec<SectionSource>) -> Self {
        debug_assert_eq!(sections.len(), layout.section_count());
        Self { sections }
    }

    pub fn of(layout: &FieldLayout, blocks: &Snapshot, registry: &LightRegistry) -> Self {
        let sections = layout
            .sections()
            .map(|(_, at)| match blocks.shared(at) {
                Ok(section) => SectionSource::Loaded(Arc::clone(section)),
                Err(Unavailable::Outside) => SectionSource::Open(registry.outside()),
                Err(_) => SectionSource::Absent(registry.unloaded()),
            })
            .collect();
        Self::new(layout, sections)
    }

    pub fn section(&self, section_index: usize) -> Option<&SectionSource> {
        self.sections.get(section_index)
    }

    #[inline]
    pub fn get(&self, index: CellIndex) -> Option<VoxelId> {
        self.sections
            .get((index >> LOCAL_BITS) as usize)
            .map(|section| section.block_at(LocalPos::from_index((index & LOCAL_MASK) as usize)))
    }

    pub fn section_loaded(&self, section_index: usize) -> bool {
        matches!(
            self.sections.get(section_index),
            Some(SectionSource::Loaded(_))
        )
    }

    pub fn section_holds_light(&self, section_index: usize) -> bool {
        matches!(
            self.sections.get(section_index),
            Some(SectionSource::Loaded(_) | SectionSource::Open(_))
        )
    }
}

pub struct LightField {
    layout: FieldLayout,
    cells: Vec<AtomicU8>,
}

impl LightField {
    pub fn new(layout: FieldLayout) -> Self {
        let zeros = vec![0u8; layout.cell_count()];
        let mut zeros = std::mem::ManuallyDrop::new(zeros);
        // SAFETY: `AtomicU8` has the size, alignment and bit validity of `u8`, so the buffer of `zeros` with its
        // length and capacity is a valid buffer of zeroed atomics.
        let cells = unsafe {
            Vec::from_raw_parts(
                zeros.as_mut_ptr() as *mut AtomicU8,
                zeros.len(),
                zeros.capacity(),
            )
        };
        Self { layout, cells }
    }

    pub fn layout(&self) -> &FieldLayout {
        &self.layout
    }

    #[inline]
    pub fn get(&self, index: CellIndex) -> Option<LightLevel> {
        self.cells
            .get(index as usize)
            .map(|cell| LightLevel::new(cell.load(Ordering::Relaxed)))
    }

    #[inline]
    pub fn set(&self, index: CellIndex, level: LightLevel) {
        if let Some(cell) = self.cells.get(index as usize) {
            cell.store(level.get(), Ordering::Relaxed);
        }
    }

    pub fn set_section(&self, section_index: usize, level: LightLevel) {
        let base = section_index * LocalPos::COUNT;
        let Some(section) = self.cells.get(base..base + LocalPos::COUNT) else {
            return;
        };
        // SAFETY: `AtomicU8` has the size and alignment of `u8` and the slice is in bounds. A seed task
        // writes only the cells of its own section, and no task reads a cell of another section before relaxing.
        unsafe {
            core::ptr::write_bytes(
                section.as_ptr().cast::<u8>().cast_mut(),
                level.get(),
                LocalPos::COUNT,
            );
        }
    }

    #[inline]
    pub fn raise(&self, index: CellIndex, level: LightLevel) -> bool {
        self.cells
            .get(index as usize)
            .is_some_and(|cell| cell.fetch_max(level.get(), Ordering::Relaxed) < level.get())
    }

    pub fn fill_section(&mut self, section_index: usize, light: &LightStorage) {
        if matches!(light, LightStorage::Empty) {
            return;
        }
        let base = section_index * LocalPos::COUNT;
        let Some(section) = self.cells.get_mut(base..base + LocalPos::COUNT) else {
            return;
        };
        let mut cells = [0u8; LocalPos::COUNT];
        light.write_field(&mut cells);
        for (cell, value) in section.iter_mut().zip(cells) {
            *cell.get_mut() = value;
        }
    }

    pub fn section_light_if_changed(
        &self,
        section_index: usize,
        published: Option<&LightStorage>,
    ) -> Option<LightStorage> {
        let cells = self.section_cells(section_index)?;
        match published {
            Some(published) if published.matches_field(&cells) => None,
            _ => Some(LightStorage::from_field(&cells)),
        }
    }

    fn section_cells(&self, section_index: usize) -> Option<[u8; LocalPos::COUNT]> {
        let base = section_index * LocalPos::COUNT;
        let section = self.cells.get(base..base + LocalPos::COUNT)?;
        let mut cells = [0u8; LocalPos::COUNT];
        for (value, cell) in cells.iter_mut().zip(section) {
            *value = cell.load(Ordering::Relaxed);
        }
        Some(cells)
    }
}
