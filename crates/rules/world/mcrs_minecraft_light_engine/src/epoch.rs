use rayon::prelude::*;

use std::sync::Arc;

use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, ColumnPos, LocalPos, SectionPos};
use rustc_hash::FxHashSet;

use crate::block::LightRegistry;
use crate::field::{BlockSnapshot, CellIndex, FieldLayout, LightField, SectionSource, block_in};
use crate::field_area::FieldArea;
use crate::level::BlockColumn;
use crate::region::{ErasePlan, Influence, Insertion, Regions, SectionErase};
use crate::relax::relax;
use crate::spread_table::SpreadTable;
use crate::world::{Edit, LightWorld, Section, SkyFloor, holds_emitter};
use mcrs_minecraft_chunk::LightStorage;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::LightLevel;

#[derive(Clone, Debug)]
pub struct SectionLight {
    pub pos: SectionPos,
    pub block_light: Option<LightStorage>,
    pub sky_light: Option<LightStorage>,
}

#[derive(Clone, Debug)]
pub struct PublishedLight {
    pub entity: u64,
    pub block_light: Option<LightStorage>,
    pub sky_light: Option<LightStorage>,
}

#[derive(Clone, Debug)]
pub struct LightUpdate {
    pub sections: Vec<SectionLight>,
    pub stats: EpochStats,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct EpochStats {
    pub block_rounds: usize,
    pub sky_rounds: usize,
    pub area_cells: usize,
}

const PARALLEL_SECTION_LIMIT: usize = 1 << 18;

struct SkyFrontier {
    floor: [i32; SectionPos::AREA],
    neighbour_top: [i32; SectionPos::AREA],
    clear_above: i32,
}

impl SkyFrontier {
    fn of<'a>(
        floors: &SkyFloor,
        section_pos: SectionPos,
        neighbour: impl Fn(i32, i32) -> Option<Option<&'a SkyFloor>>,
    ) -> Self {
        let sides = [
            (-1, 0, neighbour(-1, 0)),
            (1, 0, neighbour(1, 0)),
            (0, -1, neighbour(0, -1)),
            (0, 1, neighbour(0, 1)),
        ];
        let base_x = section_pos.x << SectionPos::BITS;
        let base_z = section_pos.z << SectionPos::BITS;
        let mut floor = [0i32; SectionPos::AREA];
        let mut neighbour_top = [i32::MIN; SectionPos::AREA];
        for (index, (floor, neighbour_top)) in floor.iter_mut().zip(&mut neighbour_top).enumerate()
        {
            let lx = (index & SectionPos::MASK) as i32;
            let lz = (index >> SectionPos::BITS) as i32;
            let (x, z) = (base_x + lx, base_z + lz);
            *floor = floors.get(BlockColumn { x, z });
            for (dx, dz, side) in &sides {
                let (nx, nz) = (lx + dx, lz + dz);
                let inside = (0..SectionPos::SIZE as i32).contains(&nx)
                    && (0..SectionPos::SIZE as i32).contains(&nz);
                let across = if inside { Some(Some(floors)) } else { *side };
                let top = match across {
                    Some(Some(across)) => across.get(BlockColumn {
                        x: x + dx,
                        z: z + dz,
                    }),
                    Some(None) => i32::MAX,
                    None => i32::MIN,
                };
                *neighbour_top = (*neighbour_top).max(top);
            }
        }
        let clear_above = floor
            .iter()
            .map(|floor| floor + 1)
            .chain(neighbour_top.iter().copied())
            .max()
            .unwrap_or(i32::MIN);
        Self {
            floor,
            neighbour_top,
            clear_above,
        }
    }

    fn clears(&self, base_y: i32) -> bool {
        base_y >= self.clear_above
    }

    fn holds(&self, local: LocalPos, y: i32) -> bool {
        let index = (local.x() as usize) | ((local.z() as usize) << SectionPos::BITS);
        let (Some(&floor), Some(&neighbour_top)) =
            (self.floor.get(index), self.neighbour_top.get(index))
        else {
            return true;
        };
        y <= floor || y < neighbour_top
    }
}

pub struct LightJob {
    registry: Arc<LightRegistry>,
    layout: FieldLayout,
    blocks: BlockSnapshot,
    published: Vec<Option<(LightStorage, LightStorage)>>,
    erase_plan: ErasePlan,
    dark: bool,
    sky_floors: Vec<Option<Arc<SkyFloor>>>,
}

impl LightJob {
    pub fn area(&self) -> FieldArea {
        self.layout.area()
    }

    pub fn run(self) -> LightUpdate {
        let LightJob {
            registry,
            layout,
            blocks,
            published,
            erase_plan,
            sky_floors,
            dark,
        } = self;

        let fill = tracing::info_span!("light_fill").entered();
        let (block_field, sky_field) = fill_fields(&layout, &published);
        drop(fill);

        let seed = tracing::info_span!("light_seed").entered();
        let seeder = Seeder::new(SeederInput {
            registry: &registry,
            layout: &layout,
            blocks: &blocks,
            published: &published,
            erase_plan: &erase_plan,
            sky_floors: &sky_floors,
            block_field: &block_field,
            sky_field: &sky_field,
            dark,
        });
        let (block_seeds, sky_seeds) = seeder.seeds();
        drop(seed);

        let relax_span = tracing::info_span!("light_relax").entered();
        let table = SpreadTable::new(&layout, &blocks, &registry);
        let (block_rounds, sky_rounds) = rayon::join(
            || relax(&block_field, &table, &blocks, &registry, block_seeds),
            || relax(&sky_field, &table, &blocks, &registry, sky_seeds),
        );
        drop(relax_span);

        let _read_back = tracing::info_span!("light_read_back").entered();
        let sections = read_back(&layout, &blocks, published, &block_field, &sky_field, dark);

        LightUpdate {
            sections,
            stats: EpochStats {
                block_rounds,
                sky_rounds,
                area_cells: layout.cell_count(),
            },
        }
    }
}

fn fill_fields(
    layout: &FieldLayout,
    published: &[Option<(LightStorage, LightStorage)>],
) -> (LightField, LightField) {
    let mut block_field = LightField::new(layout.clone());
    let mut sky_field = LightField::new(layout.clone());
    for (section_index, light) in published.iter().enumerate() {
        let Some((block_light, sky_light)) = light else {
            continue;
        };
        block_field.fill_section(section_index, block_light);
        sky_field.fill_section(section_index, sky_light);
    }
    (block_field, sky_field)
}

fn read_back(
    layout: &FieldLayout,
    blocks: &BlockSnapshot,
    published: Vec<Option<(LightStorage, LightStorage)>>,
    block_field: &LightField,
    sky_field: &LightField,
    dark: bool,
) -> Vec<SectionLight> {
    let read_back = |(section_index, was): (usize, Option<(LightStorage, LightStorage)>)| {
        if !blocks.section_loaded(section_index) {
            return None;
        }
        let (was_block, was_sky) = was.unzip();
        let block_light = if dark {
            was_block.is_none().then_some(LightStorage::Empty)
        } else {
            block_field.section_light_if_changed(section_index, was_block.as_ref())
        };
        let sky_light = sky_field.section_light_if_changed(section_index, was_sky.as_ref());
        if block_light.is_none() && sky_light.is_none() {
            return None;
        }
        Some(SectionLight {
            pos: layout.section_pos(section_index),
            block_light,
            sky_light,
        })
    };
    if layout.cell_count() >= PARALLEL_SECTION_LIMIT {
        published
            .into_par_iter()
            .enumerate()
            .filter_map(read_back)
            .collect()
    } else {
        published
            .into_iter()
            .enumerate()
            .filter_map(read_back)
            .collect()
    }
}

#[derive(Default)]
struct SectionSeeds {
    block: Vec<CellIndex>,
    sky: Vec<CellIndex>,
}

struct Seeder<'a> {
    registry: &'a LightRegistry,
    layout: &'a FieldLayout,
    blocks: &'a BlockSnapshot,
    published: &'a [Option<(LightStorage, LightStorage)>],
    erase_plan: &'a ErasePlan,
    sky_floors: &'a [Option<Arc<SkyFloor>>],
    block_field: &'a LightField,
    sky_field: &'a LightField,
    dark: bool,
    sky_frontiers: Vec<Option<SkyFrontier>>,
    new_sections: Vec<bool>,
}

struct SeederInput<'a> {
    registry: &'a LightRegistry,
    layout: &'a FieldLayout,
    blocks: &'a BlockSnapshot,
    published: &'a [Option<(LightStorage, LightStorage)>],
    erase_plan: &'a ErasePlan,
    sky_floors: &'a [Option<Arc<SkyFloor>>],
    block_field: &'a LightField,
    sky_field: &'a LightField,
    dark: bool,
}

impl<'a> Seeder<'a> {
    fn new(input: SeederInput<'a>) -> Self {
        let SeederInput {
            registry,
            layout,
            blocks,
            published,
            erase_plan,
            sky_floors,
            block_field,
            sky_field,
            dark,
        } = input;
        let sky_frontiers: Vec<Option<SkyFrontier>> = (0..layout.column_count())
            .into_par_iter()
            .map(|column_index| {
                let floors = sky_floors.get(column_index)?.as_deref()?;
                Some(SkyFrontier::of(
                    floors,
                    layout.section_pos(column_index),
                    |dx, dz| {
                        layout
                            .column_step(column_index, dx, dz)
                            .map(|neighbour| sky_floors.get(neighbour).and_then(Option::as_deref))
                    },
                ))
            })
            .collect();
        let new_sections: Vec<bool> = match erase_plan {
            ErasePlan::Inserted(_) => layout
                .sections()
                .map(|(_, pos)| erase_plan.meets(pos.blocks()) == SectionErase::All)
                .collect(),
            _ => Vec::new(),
        };
        Self {
            registry,
            layout,
            blocks,
            published,
            erase_plan,
            sky_floors,
            block_field,
            sky_field,
            dark,
            sky_frontiers,
            new_sections,
        }
    }

    fn seeds(&self) -> (Vec<CellIndex>, Vec<CellIndex>) {
        let section_count = self.layout.section_count();
        let per_section: Vec<SectionSeeds> = if self.layout.cell_count() >= PARALLEL_SECTION_LIMIT {
            (0..section_count)
                .into_par_iter()
                .map(|section_index| self.seed_section(section_index))
                .collect()
        } else {
            (0..section_count)
                .map(|section_index| self.seed_section(section_index))
                .collect()
        };
        let (block, sky): (Vec<Vec<CellIndex>>, Vec<Vec<CellIndex>>) = per_section
            .into_iter()
            .map(|seeds| (seeds.block, seeds.sky))
            .unzip();
        (block.concat(), sky.concat())
    }

    fn seed_section(&self, section_index: usize) -> SectionSeeds {
        let mut section = SectionSeeder::new(self, section_index);
        if !self.blocks.section_holds_light(section_index) {
            return section.seeds;
        }
        let Some(source) = self.blocks.section(section_index) else {
            return section.seeds;
        };

        if let ErasePlan::Inserted(insertion) = self.erase_plan
            && section.erase == SectionErase::None
        {
            section.seed_inserted(insertion);
            return section.seeds;
        }

        if self.dark
            && section.erase == SectionErase::All
            && section
                .frontier
                .is_some_and(|frontier| frontier.clears(section.base_y()))
        {
            self.sky_field.set_section(section_index, LightLevel::MAX);
            return section.seeds;
        }

        let uniform_emission = source
            .uniform_block()
            .map(|block| self.registry.emission(block));
        let emission = Emission {
            registry: self.registry,
            source,
            uniform: uniform_emission,
            has_emitter: !self.dark && source.emits_light(self.registry),
        };

        let boxed = match (self.erase_plan, section.erase) {
            (_, SectionErase::All) => Some(None),
            (ErasePlan::Everything(bounds), SectionErase::Partial) => Some(Some(*bounds)),
            _ => None,
        };
        if let Some(bounds) = boxed {
            section.seed_boxed(bounds, &emission);
        } else {
            section.seed_cells(&emission);
        }
        section.seeds
    }
}

struct Emission<'a> {
    registry: &'a LightRegistry,
    source: &'a SectionSource,
    uniform: Option<LightLevel>,
    has_emitter: bool,
}

impl Emission<'_> {
    fn at(&self, local: LocalPos) -> LightLevel {
        if !self.has_emitter {
            return LightLevel::ZERO;
        }
        self.uniform
            .unwrap_or_else(|| self.registry.emission(self.source.block_at(local)))
    }
}

struct ErasedCell {
    index: CellIndex,
    local_index: usize,
    y: i32,
    above_floor: bool,
    fresh: bool,
}

struct SectionSeeder<'a> {
    seeder: &'a Seeder<'a>,
    index: usize,
    base: CellIndex,
    pos: SectionPos,
    floors: Option<&'a SkyFloor>,
    frontier: Option<&'a SkyFrontier>,
    erase: SectionErase,
    seeds: SectionSeeds,
}

impl<'a> SectionSeeder<'a> {
    fn new(seeder: &'a Seeder<'a>, index: usize) -> Self {
        let pos = seeder.layout.section_pos(index);
        let column_index = seeder.layout.column_index(index);
        Self {
            seeder,
            index,
            base: seeder.layout.section_base(index),
            pos,
            floors: seeder
                .sky_floors
                .get(column_index)
                .and_then(Option::as_deref),
            frontier: seeder
                .sky_frontiers
                .get(column_index)
                .and_then(Option::as_ref),
            erase: seeder.erase_plan.meets(pos.blocks()),
            seeds: SectionSeeds::default(),
        }
    }

    fn base_y(&self) -> i32 {
        self.pos.y << SectionPos::BITS
    }

    fn base_x(&self) -> i32 {
        self.pos.x << SectionPos::BITS
    }

    fn base_z(&self) -> i32 {
        self.pos.z << SectionPos::BITS
    }

    fn holds(&self, local_index: usize, y: i32) -> bool {
        self.frontier
            .is_none_or(|f| f.holds(LocalPos::from_index(local_index), y))
    }

    fn seed_kept(&mut self, index: CellIndex, sky_holds: impl FnOnce() -> bool) {
        let Seeder {
            block_field,
            sky_field,
            dark,
            ..
        } = *self.seeder;
        if !dark && block_field.get(index).is_some_and(|level| !level.is_zero()) {
            self.seeds.block.push(index);
        }
        if sky_field.get(index).is_some_and(|level| !level.is_zero()) && sky_holds() {
            self.seeds.sky.push(index);
        }
    }

    fn seed_inserted(&mut self, insertion: &Insertion) {
        if let Some(floors) = self.floors
            && insertion.raises(self.pos.blocks())
        {
            self.raise_sky(floors);
        }
        self.seed_seams();
    }

    fn raise_sky(&mut self, floors: &SkyFloor) {
        let base_y = self.base_y();
        let sky_field = self.seeder.sky_field;
        if self
            .frontier
            .is_some_and(|frontier| frontier.clears(base_y))
        {
            sky_field.set_section(self.index, LightLevel::MAX);
            return;
        }
        let (base_x, base_z) = (self.base_x(), self.base_z());
        for column in 0..SectionPos::AREA {
            let floor = floors.get(BlockColumn {
                x: base_x + (column & SectionPos::MASK) as i32,
                z: base_z + (column >> SectionPos::BITS) as i32,
            });
            for ly in 0..SectionPos::SIZE {
                let y = base_y + ly as i32;
                let local_index = (ly << (2 * SectionPos::BITS)) | column;
                let index = self.base | local_index as u32;
                if y < floor || sky_field.get(index) == Some(LightLevel::MAX) {
                    continue;
                }
                sky_field.set(index, LightLevel::MAX);
                if self.holds(local_index, y) {
                    self.seeds.sky.push(index);
                }
            }
        }
    }

    fn seed_seams(&mut self) {
        let base_y = self.base_y();
        for dir in Direction::ALL {
            if !self
                .seeder
                .layout
                .section_neighbour(self.index, dir)
                .is_some_and(|next| self.seeder.new_sections.get(next).copied().unwrap_or(false))
            {
                continue;
            }
            let fixed = if dir as usize & 1 == 1 {
                SectionPos::MASK
            } else {
                0
            };
            for a in 0..SectionPos::SIZE {
                for b in 0..SectionPos::SIZE {
                    let local_index = match dir as usize >> 1 {
                        0 => (fixed << 8) | (a << 4) | b,
                        1 => (a << 8) | (fixed << 4) | b,
                        _ => (a << 8) | (b << 4) | fixed,
                    };
                    let index = self.base | local_index as u32;
                    let y = base_y + (local_index >> 8) as i32;
                    let frontier = self.frontier;
                    self.seed_kept(index, || {
                        frontier.is_none_or(|f| f.holds(LocalPos::from_index(local_index), y))
                    });
                }
            }
        }
    }

    fn seed_boxed(&mut self, bounds: Option<BoundingBox>, emission: &Emission<'_>) {
        let Seeder {
            block_field,
            sky_field,
            dark,
            ..
        } = *self.seeder;
        let fresh = self
            .seeder
            .published
            .get(self.index)
            .is_none_or(Option::is_none);
        let (base_x, base_y, base_z) = (self.base_x(), self.base_y(), self.base_z());
        let mut erased_xz = [true; SectionPos::AREA];
        let (mut erased_lo, mut erased_hi) = (i32::MIN, i32::MAX);
        if let Some(bounds) = bounds {
            for (column, erased) in erased_xz.iter_mut().enumerate() {
                let x = base_x + (column & SectionPos::MASK) as i32;
                let z = base_z + (column >> SectionPos::BITS) as i32;
                *erased = (bounds.min.x..=bounds.max.x).contains(&x)
                    && (bounds.min.z..=bounds.max.z).contains(&z);
            }
            (erased_lo, erased_hi) = (bounds.min.y, bounds.max.y);
        }
        let partial = bounds.is_some();
        let emits = !dark && (partial || emission.has_emitter);
        let mut floor = [i32::MAX; SectionPos::AREA];
        if let Some(floors) = self.floors {
            for (column, floor) in floor.iter_mut().enumerate() {
                *floor = floors.get(BlockColumn {
                    x: base_x + (column & SectionPos::MASK) as i32,
                    z: base_z + (column >> SectionPos::BITS) as i32,
                });
            }
        }
        if !partial && !dark && !emits && !fresh {
            block_field.set_section(self.index, LightLevel::ZERO);
        }
        if !partial
            && self.floors.is_some()
            && self
                .frontier
                .is_some_and(|frontier| frontier.clears(base_y))
        {
            if emits {
                for local in LocalPos::all() {
                    let index = self.base | local.index() as u32;
                    let level = emission.at(local);
                    block_field.set(index, level);
                    if !level.is_zero() {
                        self.seeds.block.push(index);
                    }
                }
            }
            sky_field.set_section(self.index, LightLevel::MAX);
            return;
        }
        let lowest = floor.iter().copied().min().unwrap_or(i32::MAX);
        if !partial && !emits && fresh && lowest > base_y + SectionPos::MASK as i32 {
            return;
        }
        for ly in 0..SectionPos::SIZE {
            let y = base_y + ly as i32;
            let erased_y = (erased_lo..=erased_hi).contains(&y);
            for (column, (&floor, &erased_column)) in floor.iter().zip(&erased_xz).enumerate() {
                let local_index = (ly << (2 * SectionPos::BITS)) | column;
                let index = self.base | local_index as u32;
                if erased_y && erased_column {
                    let erased = ErasedCell {
                        index,
                        local_index,
                        y,
                        above_floor: y >= floor,
                        fresh,
                    };
                    self.seed_erased(&erased, emits.then_some(emission));
                } else {
                    let frontier = self.frontier;
                    self.seed_kept(index, || {
                        frontier.is_none_or(|f| f.holds(LocalPos::from_index(local_index), y))
                    });
                }
            }
        }
    }

    fn seed_erased(&mut self, cell: &ErasedCell, emission: Option<&Emission<'_>>) {
        let Seeder {
            block_field,
            sky_field,
            ..
        } = *self.seeder;
        if let Some(emission) = emission {
            let level = emission.at(LocalPos::from_index(cell.local_index));
            block_field.set(cell.index, level);
            if !level.is_zero() {
                self.seeds.block.push(cell.index);
            }
        }
        if cell.above_floor {
            sky_field.set(cell.index, LightLevel::MAX);
            if self.holds(cell.local_index, cell.y) {
                self.seeds.sky.push(cell.index);
            }
        } else if !cell.fresh {
            sky_field.set(cell.index, LightLevel::ZERO);
        }
    }

    fn seed_cells(&mut self, emission: &Emission<'_>) {
        let Seeder {
            block_field,
            sky_field,
            dark,
            ..
        } = *self.seeder;
        let capacity = match self.erase {
            SectionErase::None => 0,
            _ => LocalPos::COUNT / 8,
        };
        self.seeds.block.reserve(capacity);
        self.seeds.sky.reserve(capacity);

        for local in LocalPos::all() {
            let index = self.base | local.index() as u32;
            let pos = block_in(self.pos, local);

            let erased = match self.erase {
                SectionErase::All => true,
                SectionErase::None => false,
                SectionErase::Partial => self.seeder.erase_plan.covers(pos),
            };
            if erased {
                if !dark {
                    let level = emission.at(local);
                    block_field.set(index, level);
                    if !level.is_zero() {
                        self.seeds.block.push(index);
                    }
                }

                let sky = if self
                    .floors
                    .is_some_and(|f| f.is_source(pos.x, pos.y, pos.z))
                {
                    LightLevel::MAX
                } else {
                    LightLevel::ZERO
                };
                sky_field.set(index, sky);
                if !sky.is_zero() && self.frontier.is_none_or(|f| f.holds(local, pos.y)) {
                    self.seeds.sky.push(index);
                }
            } else {
                let frontier = self.frontier;
                self.seed_kept(index, || frontier.is_none_or(|f| f.holds(local, pos.y)));
            }
        }
    }
}

impl LightWorld {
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
            if self.column_is_loaded(column) {
                if let Some(influence) = self.rescan_column(column) {
                    work.push((column, influence));
                }
            } else {
                self.forget_sky_floors(column);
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

        let blocks = BlockSnapshot::of(
            &layout,
            &self.snapshot(layout.section_box()),
            self.registry(),
        );
        let mut published: Vec<Option<(LightStorage, LightStorage)>> =
            Vec::with_capacity(layout.section_count());
        let mut dark = self
            .registry()
            .emission(self.registry().outside())
            .is_zero();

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

    pub fn update_now(&mut self, edits: impl IntoIterator<Item = Edit>) -> EpochStats {
        let work = self.apply_edits(edits);
        let Some(job) = self.prepare_batch(work.into_iter().map(|(_, influence)| influence)) else {
            return EpochStats::default();
        };
        let update = job.run();
        let stats = update.stats;
        self.apply(update);
        stats
    }

    fn edit_block(&mut self, pos: BlockPos, block: BlockStateId) -> Option<Influence> {
        let registry = Arc::clone(self.registry());
        let section = self.section_mut(SectionPos::from(pos))?;
        let old = section.blocks.get(LocalPos::from(pos));
        if !registry.light_properties_differ(old.into(), block.into()) {
            return None;
        }
        Arc::make_mut(&mut section.blocks).set(LocalPos::from(pos), block);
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
