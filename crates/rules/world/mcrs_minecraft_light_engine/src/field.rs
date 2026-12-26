use std::sync::Arc;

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

enum SectionLevels {
    Kept(LightStorage),
    Written(Box<[u8; LocalPos::COUNT]>),
}

impl SectionLevels {
    #[inline]
    fn get(&self, local_index: usize) -> LightLevel {
        LightLevel::new(match self {
            Self::Kept(light) => {
                let local = LocalPos::from_index(local_index);
                light.get(
                    usize::from(local.x()),
                    usize::from(local.y()),
                    usize::from(local.z()),
                )
            }
            Self::Written(cells) => cells.get(local_index).copied().unwrap_or_default(),
        })
    }

    #[inline]
    fn set(&mut self, local_index: usize, level: LightLevel) {
        if let Self::Kept(light) = self {
            let mut cells = Box::new([0u8; LocalPos::COUNT]);
            light.write_field(&mut cells);
            *self = Self::Written(cells);
        }
        if let Self::Written(cells) = self
            && let Some(cell) = cells.get_mut(local_index)
        {
            *cell = level.get();
        }
    }
}

pub struct LightField {
    layout: FieldLayout,
    sections: Vec<SectionLevels>,
}

impl LightField {
    pub fn new(layout: FieldLayout) -> Self {
        let sections = (0..layout.section_count())
            .map(|_| SectionLevels::Kept(LightStorage::Empty))
            .collect();
        Self { layout, sections }
    }

    pub fn layout(&self) -> &FieldLayout {
        &self.layout
    }

    #[inline]
    pub fn get(&self, index: CellIndex) -> Option<LightLevel> {
        self.sections
            .get((index >> LOCAL_BITS) as usize)
            .map(|section| section.get((index & LOCAL_MASK) as usize))
    }

    #[inline]
    pub fn set(&mut self, index: CellIndex, level: LightLevel) {
        let local_index = (index & LOCAL_MASK) as usize;
        if let Some(section) = self.sections.get_mut((index >> LOCAL_BITS) as usize)
            && section.get(local_index) != level
        {
            section.set(local_index, level);
        }
    }

    pub fn set_section(&mut self, section_index: usize, level: LightLevel) {
        let light = match level.get() {
            0 => LightStorage::Empty,
            level => LightStorage::Uniform(level),
        };
        self.fill_section(section_index, &light);
    }

    #[inline]
    pub fn raise(&mut self, index: CellIndex, level: LightLevel) -> bool {
        let local_index = (index & LOCAL_MASK) as usize;
        let Some(section) = self.sections.get_mut((index >> LOCAL_BITS) as usize) else {
            return false;
        };
        if section.get(local_index).get() >= level.get() {
            return false;
        }
        section.set(local_index, level);
        true
    }

    pub fn fill_section(&mut self, section_index: usize, light: &LightStorage) {
        if let Some(section) = self.sections.get_mut(section_index) {
            *section = SectionLevels::Kept(light.clone());
        }
    }

    pub fn section_light_if_changed(
        &self,
        section_index: usize,
        published: Option<&LightStorage>,
    ) -> Option<LightStorage> {
        match self.sections.get(section_index)? {
            SectionLevels::Kept(light) => (published != Some(light)).then(|| light.clone()),
            SectionLevels::Written(cells) => match published {
                Some(published) if published.matches_field(cells) => None,
                _ => Some(LightStorage::from_field(cells)),
            },
        }
    }
}
