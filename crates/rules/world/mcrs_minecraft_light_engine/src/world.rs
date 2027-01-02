use std::collections::hash_map::Entry;
use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet};

use mcrs_minecraft_chunk::{ChunkBlocks, ColumnHeights, PalettedContainer, SectionStates, VoxelId};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, ColumnPos, LocalPos, SectionPos};

use crate::block::LightRegistry;
use crate::epoch::{LightJob, LightUpdate, PublishedLight};
use crate::field::{BlockSnapshot, FieldLayout};
use crate::field_area::FieldArea;
use crate::level::{BlockColumn, LightBounds, SECTION_WIDTH};
use crate::region::{Influence, Regions};
use crate::sky_floor::SkyFloor;
use mcrs_minecraft_chunk::LightStorage;
use mcrs_minecraft_volume::{Access, BlockVolume, ColumnLayout, SectionBox, Unavailable, Volume};
use mcrs_minecraft_volume_paletted::{PalettedSection, Snapshot};

#[derive(Clone, Debug)]
pub struct Section {
    pub entity: u64,
    pub blocks: ChunkBlocks,
    pub block_light: LightStorage,
    pub sky_light: LightStorage,
    pub lit: bool,
    pub emits: bool,
}

impl Section {
    pub(crate) fn new(registry: &LightRegistry, entity: u64, blocks: ChunkBlocks) -> Self {
        let emits = holds_emitter(registry, &blocks);
        Self {
            entity,
            blocks,
            block_light: LightStorage::Empty,
            sky_light: LightStorage::Empty,
            lit: false,
            emits,
        }
    }
}

pub(crate) fn holds_emitter(registry: &LightRegistry, blocks: &SectionStates) -> bool {
    match blocks {
        PalettedContainer::Homogeneous(block) => !registry.emission((*block).into()).is_zero(),
        PalettedContainer::Heterogeneous(data) => data
            .entries()
            .iter()
            .any(|entry| !registry.emission(entry.value.into()).is_zero()),
    }
}

#[derive(Clone, Debug)]
pub enum Edit {
    SetBlock {
        pos: BlockPos,
        block: BlockStateId,
    },
    LoadSection {
        pos: SectionPos,
        entity: u64,
        blocks: ChunkBlocks,
    },
    ReplaceSection {
        pos: SectionPos,
        entity: u64,
        blocks: ChunkBlocks,
    },
    UnloadSection {
        pos: SectionPos,
    },
    SetColumnSurface {
        column: ColumnPos,
        surface: Arc<ColumnHeights>,
    },
}

impl Edit {
    pub fn column(&self) -> ColumnPos {
        match self {
            Edit::SetBlock { pos, .. } => ColumnPos::from(*pos),
            Edit::LoadSection { pos, .. }
            | Edit::ReplaceSection { pos, .. }
            | Edit::UnloadSection { pos } => ColumnPos::from(*pos),
            Edit::SetColumnSurface { column, .. } => *column,
        }
    }
}

#[derive(Clone, Copy)]
enum SkyColumnSection<'a> {
    Uniform(VoxelId),
    Blocks(&'a SectionStates),
}

#[derive(Default)]
struct LightColumn {
    sections: u32,
    sky_floor: Option<Arc<SkyFloor>>,
    surface: Option<Arc<ColumnHeights>>,
}

pub struct LightWorld {
    registry: Arc<LightRegistry>,
    bounds: LightBounds,
    sky: bool,
    sections: FxHashMap<SectionPos, Section>,
    columns: FxHashMap<ColumnPos, LightColumn>,
}

impl LightWorld {
    pub fn new(registry: Arc<LightRegistry>, bounds: LightBounds) -> Self {
        Self {
            registry,
            bounds,
            sky: true,
            sections: FxHashMap::default(),
            columns: FxHashMap::default(),
        }
    }

    pub fn without_sky(mut self) -> Self {
        self.sky = false;
        self
    }

    pub fn registry(&self) -> &Arc<LightRegistry> {
        &self.registry
    }

    pub fn bounds(&self) -> LightBounds {
        self.bounds
    }

    pub fn section(&self, pos: SectionPos) -> Option<&Section> {
        self.sections.get(&pos)
    }

    pub fn section_mut(&mut self, pos: SectionPos) -> Option<&mut Section> {
        self.sections.get_mut(&pos)
    }

    pub(crate) fn insert_section(&mut self, pos: SectionPos, section: Section) -> bool {
        let replaced = self.sections.insert(pos, section).is_some();
        let column = self.columns.entry(ColumnPos::from(pos)).or_default();
        column.surface = None;
        if !replaced {
            column.sections += 1;
        }
        replaced
    }

    pub(crate) fn remove_section(&mut self, pos: SectionPos) -> Option<Section> {
        let section = self.sections.remove(&pos)?;
        if let Entry::Occupied(mut column) = self.columns.entry(ColumnPos::from(pos)) {
            column.get_mut().sections -= 1;
            if column.get().sections == 0 {
                column.remove();
            }
        }
        Some(section)
    }

    pub(crate) fn set_column_surface(&mut self, column: ColumnPos, surface: Arc<ColumnHeights>) {
        if let Some(column) = self.columns.get_mut(&column) {
            column.surface = Some(surface);
        }
    }

    pub(crate) fn forget_column_surface(&mut self, column: ColumnPos) {
        if let Some(column) = self.columns.get_mut(&column) {
            column.surface = None;
        }
    }

    fn column_surface(&self, column: ColumnPos) -> Option<&ColumnHeights> {
        self.columns.get(&column)?.surface.as_deref()
    }

    pub(crate) fn is_outside_world(&self, pos: SectionPos) -> bool {
        self.bounds.is_outside(pos.y * SECTION_WIDTH)
    }

    pub fn sky_floor(&self, column: BlockColumn) -> i32 {
        self.columns
            .get(&column.section_column())
            .and_then(|held| held.sky_floor.as_ref())
            .map_or(SkyFloor::NO_SOURCES, |floor| floor.get(column))
    }

    pub(crate) fn sky_floors_of(&self, section_column: ColumnPos) -> Option<Arc<SkyFloor>> {
        self.columns.get(&section_column)?.sky_floor.clone()
    }

    pub(crate) fn rescan_sky_floor(&mut self, column: BlockColumn) -> (i32, i32) {
        if !self.sky {
            return (SkyFloor::NO_SOURCES, SkyFloor::NO_SOURCES);
        }
        let previous = self.sky_floor(column);
        let section_column = column.section_column();
        let floor = self.scan_sky_floor(
            VoxelId::OUTSIDE,
            self.sky_column_top_down(section_column),
            local_x_of(column),
            local_z_of(column),
            self.column_surface(section_column),
        );
        let bottom = self.bounds.min_light_y();
        if let Some(held) = self.columns.get_mut(&section_column) {
            Arc::make_mut(
                held.sky_floor
                    .get_or_insert_with(|| Arc::new(SkyFloor::new(bottom))),
            )
            .set(column, floor);
        }
        (previous, floor)
    }

    pub(crate) fn rescan_column(&mut self, section_column: ColumnPos) -> Option<Influence> {
        if !self.sky {
            return None;
        }
        let held = self.columns.get(&section_column)?;
        let stack: Vec<_> = self.sky_column_top_down(section_column).collect();
        let (below_uniform, entering) = self.skip_uniform_sky(&stack);
        let surface = held.surface.as_deref();
        let published = held.sky_floor.as_deref();
        let mut floors = SkyFloor::new(self.bounds.min_light_y());
        let mut moved: Option<(i32, i32)> = None;
        let mut lowered_only = true;
        for column in Self::block_columns_of(section_column) {
            let (local_x, local_z) = (local_x_of(column), local_z_of(column));
            let floor = self.scan_sky_floor(
                entering,
                below_uniform.iter().copied(),
                local_x,
                local_z,
                surface,
            );
            floors.set(column, floor);
            let previous = published.map_or(SkyFloor::NO_SOURCES, |f| f.get(column));
            lowered_only &= floor <= previous;
            if let Some((low, high)) = self.bounds.sky_flip_span(previous, floor) {
                moved = Some(match moved {
                    Some((lo, hi)) => (lo.min(low), hi.max(high)),
                    None => (low, high),
                });
            }
        }
        self.columns.get_mut(&section_column)?.sky_floor = Some(Arc::new(floors));
        moved.map(|(low, high)| {
            let (x, z) = (
                section_column.x * SECTION_WIDTH,
                section_column.z * SECTION_WIDTH,
            );
            let core = BoundingBox {
                min: BlockPos::new(x, low, z),
                max: BlockPos::new(x + SECTION_WIDTH - 1, high, z + SECTION_WIDTH - 1),
            };
            if lowered_only {
                Influence::raised(core)
            } else {
                Influence::new(core)
            }
        })
    }

    fn sky_column_top_down(
        &self,
        section_column: ColumnPos,
    ) -> impl Iterator<Item = (i32, SkyColumnSection<'_>)> {
        self.bounds.light_sections().rev().map(move |section_y| {
            let pos = SectionPos::new(section_column.x, section_y, section_column.z);
            let section = match self.sections.get(&pos) {
                Some(section) => match &*section.blocks {
                    PalettedContainer::Homogeneous(block) => {
                        SkyColumnSection::Uniform((*block).into())
                    }
                    PalettedContainer::Heterogeneous(_) => {
                        SkyColumnSection::Blocks(&section.blocks)
                    }
                },
                None if self.is_outside_world(pos) => SkyColumnSection::Uniform(VoxelId::OUTSIDE),
                None => SkyColumnSection::Uniform(VoxelId::UNLOADED),
            };
            (section_y, section)
        })
    }

    fn scan_sky_floor<'a>(
        &self,
        entering: VoxelId,
        stack: impl Iterator<Item = (i32, SkyColumnSection<'a>)>,
        local_x: u8,
        local_z: u8,
        surface: Option<&ColumnHeights>,
    ) -> i32 {
        let surface = surface.map_or(i32::MAX, |surface| {
            surface.get(local_x as usize, local_z as usize)
        });
        let mut above = entering;
        for (section_y, section) in stack {
            let top = |block| {
                if self.registry.breaks_sky_column(above, block) {
                    return Err(section_y * SECTION_WIDTH + SECTION_WIDTH);
                }
                if self.registry.breaks_sky_column(block, block) {
                    return Err(section_y * SECTION_WIDTH + SECTION_WIDTH - 1);
                }
                Ok(block)
            };
            match section {
                SkyColumnSection::Uniform(block) => match top(block) {
                    Ok(block) => above = block,
                    Err(floor) => return floor,
                },
                SkyColumnSection::Blocks(blocks) if section_y * SECTION_WIDTH >= surface => {
                    let air = blocks
                        .get_local(LocalPos::new(local_x, SectionPos::MASK as u8, local_z))
                        .into();
                    match top(air) {
                        Ok(block) => above = block,
                        Err(floor) => return floor,
                    }
                }
                SkyColumnSection::Blocks(blocks) => {
                    for local_y in (0..SectionPos::SIZE as u8).rev() {
                        let below = blocks
                            .get_local(LocalPos::new(local_x, local_y, local_z))
                            .into();
                        if self.registry.breaks_sky_column(above, below) {
                            return section_y * SECTION_WIDTH + i32::from(local_y) + 1;
                        }
                        above = below;
                    }
                }
            }
        }
        self.bounds.min_light_y()
    }

    fn skip_uniform_sky<'s, 'a>(
        &self,
        mut stack: &'s [(i32, SkyColumnSection<'a>)],
    ) -> (&'s [(i32, SkyColumnSection<'a>)], VoxelId) {
        let mut above = VoxelId::OUTSIDE;
        while let Some(((_, SkyColumnSection::Uniform(block)), below)) = stack.split_first() {
            if self.registry.breaks_sky_column(above, *block)
                || self.registry.breaks_sky_column(*block, *block)
            {
                break;
            }
            above = *block;
            stack = below;
        }
        (stack, above)
    }

    pub(crate) fn block_columns_of(section_column: ColumnPos) -> impl Iterator<Item = BlockColumn> {
        let base_x = section_column.x * SECTION_WIDTH;
        let base_z = section_column.z * SECTION_WIDTH;
        (0..SECTION_WIDTH).flat_map(move |dz| {
            (0..SECTION_WIDTH).map(move |dx| BlockColumn {
                x: base_x + dx,
                z: base_z + dz,
            })
        })
    }

    pub fn apply_edits(
        &mut self,
        edits: impl IntoIterator<Item = Edit>,
    ) -> Vec<(ColumnPos, Influence)> {
        let mut work = Vec::new();
        let mut columns_to_rescan: FxHashSet<ColumnPos> = FxHashSet::default();

        for edit in edits {
            let column = edit.column();
            let influence = match edit {
                Edit::SetBlock { pos, block } => self.edit_block(pos, block),
                Edit::LoadSection {
                    pos,
                    entity,
                    blocks,
                } => {
                    let section = Section::new(self.registry(), entity, blocks);
                    let replaced = self.insert_section(pos, section);
                    columns_to_rescan.insert(column);
                    Some(if replaced {
                        Influence::new(pos.blocks())
                    } else {
                        Influence::loaded(pos)
                    })
                }
                Edit::ReplaceSection {
                    pos,
                    entity,
                    blocks,
                } => {
                    let section = Section::new(self.registry(), entity, blocks);
                    self.insert_section(pos, section);
                    columns_to_rescan.insert(column);
                    Some(Influence::new(pos.blocks()))
                }
                Edit::UnloadSection { pos } => self.remove_section(pos).map(|_| {
                    columns_to_rescan.insert(column);
                    Influence::new(pos.blocks())
                }),
                Edit::SetColumnSurface { column, surface } => {
                    self.set_column_surface(column, surface);
                    None
                }
            };
            if let Some(influence) = influence {
                work.push((column, influence));
            }
        }

        for column in columns_to_rescan {
            if let Some(influence) = self.rescan_column(column) {
                work.push((column, influence));
            }
        }

        work
    }

    pub fn prepare_batch(
        &mut self,
        influences: impl IntoIterator<Item = Influence>,
    ) -> Option<LightJob> {
        let mut regions = Regions::default();
        for influence in influences {
            regions.push(influence);
        }

        let influenced = regions.bounds()?;
        let layout =
            FieldLayout::new(FieldArea::covering(influenced.inflated(1)).within(self.bounds()));

        let blocks = BlockSnapshot::of(&layout, &self.snapshot(layout.section_box()));
        let mut published: Vec<Option<(LightStorage, LightStorage)>> =
            Vec::with_capacity(layout.section_count());
        let mut dark = self.registry().emission(VoxelId::OUTSIDE).is_zero();

        for (_, section_pos) in layout.sections() {
            match self.section(section_pos) {
                Some(section) => {
                    dark &= !section.emits && section.block_light == LightStorage::Empty;
                    published.push(
                        section
                            .lit
                            .then(|| (section.block_light.clone(), section.sky_light.clone())),
                    );
                }
                None => published.push(None),
            }
        }

        let sky_floors = (0..layout.column_count())
            .map(|index| {
                let pos = layout.section_pos(index);
                self.sky_floors_of(ColumnPos::new(pos.x, pos.z))
            })
            .collect();
        let erase_plan = regions.erase_plan(layout.cell_count() as u64, influenced);
        Some(LightJob {
            registry: Arc::clone(self.registry()),
            blocks,
            layout,
            published,
            erase_plan,
            sky_floors,
            dark,
        })
    }

    pub fn apply(&mut self, update: LightUpdate) -> Vec<PublishedLight> {
        let mut published = Vec::with_capacity(update.sections.len());
        for section_light in update.sections {
            let Some(section) = self.section_mut(section_light.pos) else {
                continue;
            };
            if let Some(light) = &section_light.block_light {
                section.block_light = light.clone();
            }
            if let Some(light) = &section_light.sky_light {
                section.sky_light = light.clone();
            }
            section.lit = true;
            published.push(PublishedLight {
                entity: section.entity,
                block_light: section_light.block_light,
                sky_light: section_light.sky_light,
            });
        }
        published
    }

    fn edit_block(&mut self, pos: BlockPos, block: BlockStateId) -> Option<Influence> {
        let registry = Arc::clone(self.registry());
        let section = self.section_mut(SectionPos::from(pos))?;
        let old = section.blocks.get_local(LocalPos::from(pos));
        if !registry.light_properties_differ(old.into(), block.into()) {
            return None;
        }
        section
            .blocks
            .make_mut()
            .set_local(LocalPos::from(pos), block);
        if !registry.emission(block.into()).is_zero() {
            section.emits = true;
        } else if !registry.emission(old.into()).is_zero() {
            section.emits = holds_emitter(&registry, &section.blocks);
        }
        self.forget_column_surface(ColumnPos::from(pos));

        let column = BlockColumn { x: pos.x, z: pos.z };
        let (old_floor, new_floor) = self.rescan_sky_floor(column);

        let mut low = pos.y;
        let mut high = pos.y;
        if let Some((segment_low, segment_high)) = self.bounds().sky_flip_span(old_floor, new_floor)
        {
            low = low.min(segment_low);
            high = high.max(segment_high);
        }

        let core = BoundingBox {
            min: BlockPos::new(pos.x, low, pos.z),
            max: BlockPos::new(pos.x, high, pos.z),
        };
        Some(Influence::new(core))
    }
}

impl Volume for LightWorld {
    fn bounds(&self) -> BoundingBox {
        BoundingBox {
            min: BlockPos::new(i32::MIN, self.bounds.min_block_y(), i32::MIN),
            max: BlockPos::new(i32::MAX, self.bounds.max_block_y(), i32::MAX),
        }
    }

    fn access(&self, section: SectionPos) -> Access {
        if self.is_outside_world(section) {
            Access::Outside
        } else if self.sections.contains_key(&section) {
            Access::Read
        } else {
            Access::Unloaded
        }
    }

    fn column_layout(&self) -> Option<ColumnLayout> {
        ColumnLayout::new(
            self.bounds.min_section_y,
            self.bounds
                .max_section_y
                .abs_diff(self.bounds.min_section_y)
                .saturating_add(1),
        )
    }
}

impl LightWorld {
    fn shared(&self, at: SectionPos) -> Result<&ChunkBlocks, Unavailable> {
        match self.sections.get(&at) {
            Some(section) => Ok(&section.blocks),
            None if self.is_outside_world(at) => Err(Unavailable::Outside),
            None => Err(Unavailable::Unloaded),
        }
    }
}

impl BlockVolume for LightWorld {
    type Section<'a> = PalettedSection<'a>;

    fn section(&self, at: SectionPos) -> Result<PalettedSection<'_>, Unavailable> {
        self.shared(at).map(|blocks| PalettedSection(blocks))
    }
}

impl LightWorld {
    pub(crate) fn snapshot(&self, area: SectionBox) -> Snapshot {
        Snapshot::take(area, self.column_layout(), |at| self.shared(at).cloned())
    }
}

fn local_x_of(column: BlockColumn) -> u8 {
    (column.x & SectionPos::MASK as i32) as u8
}

fn local_z_of(column: BlockColumn) -> u8 {
    (column.z & SectionPos::MASK as i32) as u8
}
