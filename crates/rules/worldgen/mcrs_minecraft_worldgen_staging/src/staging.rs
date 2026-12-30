use crate::ColumnBlocks;
use mcrs_minecraft_block_entity::SavedBlockEntity;
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_chunk::{
    ColumnHeights, PalettedContainer, VoxelId,
    voxel_palette::{BiomePalette, BlockPalette},
};
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, HeightmapPredicates, rebuild_column_heightmaps,
};
use mcrs_minecraft_scheduled_tick::PendingTick;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_feature::placer::GenerationKinds;
use mcrs_minecraft_worldgen_template_place::GeneratedEntity;
use mcrs_voxel::{ColumnPos, LocalPos, SectionPos};
use rustc_hash::FxHashMap;
use std::hash::Hash;
use std::mem::{size_of, size_of_val};
use std::{ops::Range, sync::Arc};
use tracing::info_span;

pub type SectionData = (BlockPalette, BiomePalette);

#[derive(Debug, Clone)]
pub struct TerrainHeightmaps {
    pub surface: ColumnHeights,
    pub solid: ColumnHeights,
    solid_lowest: i32,
    solid_highest: i32,
}

impl TerrainHeightmaps {
    pub fn new(surface: ColumnHeights, solid: ColumnHeights) -> Self {
        let mut lowest = i32::MAX;
        let mut highest = i32::MIN;
        for z in 0..SectionPos::SIZE {
            for x in 0..SectionPos::SIZE {
                let height = solid.get(x, z);
                lowest = lowest.min(height);
                highest = highest.max(height);
            }
        }
        Self {
            surface,
            solid,
            solid_lowest: lowest,
            solid_highest: highest,
        }
    }

    pub(crate) fn solid_reaches(&self, xs: Range<i32>, zs: Range<i32>, floor: i32) -> bool {
        if self.solid_highest < floor {
            return false;
        }
        if self.solid_lowest >= floor {
            return true;
        }
        zs.into_iter().any(|z| {
            xs.clone()
                .any(|x| self.solid.get((x & 15) as usize, (z & 15) as usize) >= floor)
        })
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Planning,
    Filling,
    Filled,
    Running(u8),
    Ran(u8),
    Merging(u8),
    Merged(u8),
    Delivered,
}

impl Stage {
    fn ordinal(self) -> u32 {
        let rung = |rung: u8, phase: u32| 3 + u32::from(rung) * 4 + phase;
        match self {
            Stage::Planning => 0,
            Stage::Filling => 1,
            Stage::Filled => 2,
            Stage::Running(at) => rung(at, 0),
            Stage::Ran(at) => rung(at, 1),
            Stage::Merging(at) => rung(at, 2),
            Stage::Merged(at) => rung(at, 3),
            Stage::Delivered => u32::MAX,
        }
    }
}

impl Ord for Stage {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.ordinal().cmp(&other.ordinal())
    }
}

impl PartialOrd for Stage {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[must_use]
pub fn ladder_reach(rungs: usize) -> i32 {
    i32::try_from(rungs).unwrap_or(i32::MAX).saturating_mul(2)
}

const fn mod3(value: i32) -> i32 {
    let remainder = value % 3;
    if remainder < 0 {
        remainder + 3
    } else {
        remainder
    }
}

pub const fn rank(col: ColumnPos) -> u8 {
    (mod3(col.x) * 3 + mod3(col.z)) as u8
}

pub const fn cell_index(slot: usize, local: LocalPos) -> u32 {
    (slot * LocalPos::COUNT + local.index()) as u32
}

pub enum RungMerge {
    Carried,
    Pending {
        base: Arc<FilledSnapshot>,
        deltas: Vec<Arc<ColumnDelta>>,
    },
}

pub struct ColumnDelta {
    pub source_rank: u8,
    pub writes: Vec<(u32, VoxelId)>,
    pub block_entities: Vec<SavedBlockEntity>,
    pub entities: Vec<GeneratedEntity>,
    pub ticks: Vec<PendingTick<GenerationKinds>>,
}

#[derive(Clone)]
pub struct FilledSnapshot {
    pub col: ColumnPos,
    pub layout: ColumnLayout,
    pub sections: Vec<Option<SectionData>>,
    pub terrain: TerrainHeightmaps,
    pub maps: ColumnHeightmapSet,
    pub block_entities: Vec<SavedBlockEntity>,
    pub entities: Vec<GeneratedEntity>,
    pub ticks: Vec<PendingTick<GenerationKinds>>,
}

impl ColumnDelta {
    fn bytes_held(&self) -> usize {
        [
            size_of::<Self>(),
            size_of_val(self.writes.as_slice()),
            size_of_val(self.block_entities.as_slice()),
            size_of_val(self.entities.as_slice()),
            size_of_val(self.ticks.as_slice()),
        ]
        .into_iter()
        .fold(0, usize::saturating_add)
    }
}

fn palette_bytes<V: Hash + Eq + Copy, const DIM: usize>(
    palette: &PalettedContainer<V, DIM>,
) -> usize {
    match palette {
        PalettedContainer::Homogeneous(_) => 0,
        PalettedContainer::Heterogeneous(data) => size_of_val(&**data),
    }
}

impl FilledSnapshot {
    fn bytes_held(&self) -> usize {
        let palettes = self
            .sections
            .iter()
            .flatten()
            .map(|(blocks, biomes)| {
                palette_bytes(&blocks.0).saturating_add(palette_bytes(&biomes.0))
            })
            .fold(0, usize::saturating_add);
        [
            size_of::<Self>(),
            size_of_val(self.sections.as_slice()),
            palettes,
            size_of_val(self.block_entities.as_slice()),
            size_of_val(self.entities.as_slice()),
            size_of_val(self.ticks.as_slice()),
        ]
        .into_iter()
        .fold(0, usize::saturating_add)
    }

    #[inline]
    pub fn slot(&self, world_y: i32) -> Option<usize> {
        self.layout.index_of(world_y >> 4)
    }
}

pub type RegionSnapshots = [Arc<FilledSnapshot>; 9];

#[inline]
pub(crate) fn region_slot(center: ColumnPos, col: ColumnPos) -> Option<usize> {
    let dx = col.x - center.x;
    let dz = col.z - center.z;
    if !(-1..=1).contains(&dx) || !(-1..=1).contains(&dz) {
        return None;
    }
    Some(((dz + 1) * 3 + (dx + 1)) as usize)
}

#[inline]
pub fn region_column(center: ColumnPos, slot: usize) -> ColumnPos {
    ColumnPos::new(
        center.x + (slot % 3) as i32 - 1,
        center.z + (slot / 3) as i32 - 1,
    )
}

#[derive(Default)]
struct ColumnEntry {
    stage: Option<Stage>,
    filled: Option<Arc<FilledSnapshot>>,
    staged: Vec<Option<Arc<FilledSnapshot>>>,
    out: Vec<[Option<Arc<ColumnDelta>>; 9]>,
    entities_taken: bool,
}

impl ColumnEntry {
    fn slot_mut<T: Default>(row: &mut Vec<T>, index: usize) -> Option<&mut T> {
        if row.len() <= index {
            row.resize_with(index + 1, T::default);
        }
        row.get_mut(index)
    }

    fn top(&self) -> Option<&Arc<FilledSnapshot>> {
        self.staged
            .iter()
            .rev()
            .flatten()
            .next()
            .or(self.filled.as_ref())
    }

    fn bytes_held(&self) -> usize {
        let snapshots = || self.filled.iter().chain(self.staged.iter().flatten());
        let snapshot_bytes = snapshots()
            .enumerate()
            .filter(|&(at, snapshot)| {
                !snapshots()
                    .take(at)
                    .any(|earlier| Arc::ptr_eq(earlier, snapshot))
            })
            .map(|(_, snapshot)| snapshot.bytes_held())
            .fold(0, usize::saturating_add);
        self.out
            .iter()
            .flatten()
            .flatten()
            .map(|delta| delta.bytes_held())
            .fold(snapshot_bytes, usize::saturating_add)
    }
}

#[derive(Default)]
pub struct StagingStore {
    columns: FxHashMap<ColumnPos, ColumnEntry>,
}

impl StagingStore {
    #[inline]
    pub fn stage(&self, col: ColumnPos) -> Option<Stage> {
        self.columns.get(&col)?.stage
    }

    #[inline]
    pub fn set_stage(&mut self, col: ColumnPos, stage: Stage) {
        self.columns.entry(col).or_default().stage = Some(stage);
    }

    pub fn forget(&mut self, col: ColumnPos) {
        self.columns.remove(&col);
    }

    pub fn tombstone(&mut self, col: ColumnPos) {
        if let Some(entry) = self.columns.get_mut(&col) {
            entry.filled = None;
            entry.staged = Vec::new();
            entry.out = Vec::new();
        }
    }

    pub fn insert_filled(&mut self, snapshot: FilledSnapshot) {
        let col = snapshot.col;
        self.columns.entry(col).or_default().filled = Some(Arc::new(snapshot));
    }

    pub(crate) fn insert_staged(
        &mut self,
        col: ColumnPos,
        rung: usize,
        staged: Arc<FilledSnapshot>,
    ) {
        let entry = self.columns.entry(col).or_default();
        if let Some(held) = ColumnEntry::slot_mut(&mut entry.staged, rung) {
            *held = Some(staged);
        }
    }

    pub(crate) fn base(&self, col: ColumnPos, rung: usize) -> Option<&Arc<FilledSnapshot>> {
        let entry = self.columns.get(&col)?;
        match rung.checked_sub(1) {
            Some(below) => entry.staged.get(below)?.as_ref(),
            None => entry.filled.as_ref(),
        }
    }

    pub fn carry_or_take_merge(&mut self, col: ColumnPos, rung: usize) -> Option<RungMerge> {
        let base = self.base(col, rung).cloned()?;
        let deltas = self.deltas(col, rung);
        let untouched = deltas
            .iter()
            .all(|delta| delta.writes.is_empty() && delta.block_entities.is_empty());
        if untouched {
            self.commit_merge(col, rung, base);
            return Some(RungMerge::Carried);
        }
        Some(RungMerge::Pending { base, deltas })
    }

    pub fn commit_merge(&mut self, col: ColumnPos, rung: usize, merged: Arc<FilledSnapshot>) {
        self.insert_staged(col, rung, merged);
        self.set_stage(col, Stage::Merged(rung as u8));
    }

    pub fn deliver(&mut self, col: ColumnPos) -> Vec<SavedBlockEntity> {
        self.set_stage(col, Stage::Delivered);
        self.take_entities(col);
        self.block_entities(col)
    }

    pub fn merged(&self, col: ColumnPos) -> Option<&Arc<FilledSnapshot>> {
        self.columns.get(&col).and_then(ColumnEntry::top)
    }

    pub fn take_merged(&mut self, col: ColumnPos) -> Option<Arc<FilledSnapshot>> {
        let ColumnEntry { filled, staged, .. } = self.columns.remove(&col)?;
        staged.into_iter().rev().flatten().next().or(filled)
    }

    pub fn release_merged_below(&mut self, col: ColumnPos, rung: usize) {
        let Some(entry) = self.columns.get_mut(&col) else {
            return;
        };
        for row in entry.out.iter_mut().take(rung.saturating_add(1)) {
            *row = Default::default();
        }
        if entry.staged.get(rung).is_none_or(Option::is_none) {
            return;
        }
        entry.filled = None;
        for staged in entry.staged.iter_mut().take(rung) {
            *staged = None;
        }
    }

    #[must_use]
    pub(crate) fn block_entities(&self, col: ColumnPos) -> Vec<SavedBlockEntity> {
        self.columns
            .get(&col)
            .and_then(ColumnEntry::top)
            .map(|snapshot| snapshot.block_entities.clone())
            .unwrap_or_default()
    }

    pub(crate) fn take_entities(&mut self, col: ColumnPos) -> Vec<GeneratedEntity> {
        let Some(entry) = self.columns.get_mut(&col) else {
            return Vec::new();
        };
        if std::mem::replace(&mut entry.entities_taken, true) {
            return Vec::new();
        }
        entry
            .top()
            .map(|snapshot| snapshot.entities.clone())
            .unwrap_or_default()
    }

    pub fn push_delta(
        &mut self,
        source: ColumnPos,
        rung: usize,
        target: ColumnPos,
        delta: ColumnDelta,
    ) {
        let Some(slot) = region_slot(source, target) else {
            debug_assert!(false, "{source:?} wrote into {target:?}, outside its 3×3");
            return;
        };
        let entry = self.columns.entry(source).or_default();
        if let Some(held) =
            ColumnEntry::slot_mut(&mut entry.out, rung).and_then(|row| row.get_mut(slot))
        {
            *held = Some(Arc::new(delta));
        }
    }

    pub fn deltas(&self, col: ColumnPos, rung: usize) -> Vec<Arc<ColumnDelta>> {
        let mut by_rank: [Option<Arc<ColumnDelta>>; 9] = Default::default();
        for slot in 0..9 {
            let source = region_column(col, slot);
            let Some(entry) = self.columns.get(&source) else {
                continue;
            };
            let Some(delta) = entry
                .out
                .get(rung)
                .and_then(|row| row.get(region_slot(source, col)?)?.clone())
            else {
                continue;
            };
            if let Some(held) = by_rank.get_mut(usize::from(rank(source))) {
                *held = Some(delta);
            }
        }
        by_rank.into_iter().flatten().collect()
    }

    pub fn region(&self, col: ColumnPos, rung: usize) -> Option<RegionSnapshots> {
        let slots: Vec<_> = (0..9)
            .map(|slot| self.base(region_column(col, slot), rung).cloned())
            .collect::<Option<_>>()?;
        slots.try_into().ok()
    }

    pub fn neighbourhood_reached(&self, col: ColumnPos, stage: Stage) -> bool {
        (0..9).all(|slot| {
            self.stage(region_column(col, slot))
                .is_some_and(|at| at >= stage)
        })
    }

    pub fn stages(&self) -> impl Iterator<Item = (ColumnPos, Stage)> + '_ {
        self.columns
            .iter()
            .filter_map(|(col, entry)| Some((*col, entry.stage?)))
    }

    pub fn len(&self) -> usize {
        self.columns.len()
    }

    #[must_use]
    pub fn bytes_held(&self) -> usize {
        self.columns
            .values()
            .map(ColumnEntry::bytes_held)
            .fold(0, usize::saturating_add)
    }

    pub fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }
}

pub fn merge_column(
    mut merged: FilledSnapshot,
    deltas: &[Arc<ColumnDelta>],
    predicates: &HeightmapPredicates,
    block_entity_of_state: &[Option<BlockEntityType>],
) -> FilledSnapshot {
    let _span = info_span!("world::column_merge").entered();
    let block_entities = std::mem::take(&mut merged.block_entities);
    merged
        .ticks
        .extend(deltas.iter().flat_map(|delta| delta.ticks.iter()).copied());
    let mut touched = [false; SectionPos::AREA];
    let mut any_touched = false;
    for &(cell, state) in deltas.iter().flat_map(|delta| &delta.writes) {
        let (slot, index) = (
            cell as usize / ColumnBlocks::SECTION_VOLUME,
            cell as usize % ColumnBlocks::SECTION_VOLUME,
        );
        if let Some(Some((blocks, _))) = merged.sections.get_mut(slot) {
            let local = LocalPos::from_index(index);

            blocks.0.set(
                local.x() as usize,
                local.y() as usize,
                local.z() as usize,
                state,
            );
            if let Some(column) =
                touched.get_mut(local.z() as usize * SectionPos::SIZE + local.x() as usize)
            {
                *column = true;
            }
            any_touched = true;
        }
    }
    if any_touched {
        rebuild_column_heightmaps(
            &mut merged.maps,
            &merged.sections,
            merged.layout,
            predicates,
            &touched,
        );
    }
    merged.block_entities = settle_block_entities(
        block_entities
            .iter()
            .chain(deltas.iter().flat_map(|delta| delta.block_entities.iter())),
        &merged,
        block_entity_of_state,
    );
    merged.entities.extend(
        deltas
            .iter()
            .flat_map(|delta| delta.entities.iter())
            .cloned(),
    );
    merged
}

fn settle_block_entities<'a>(
    entities: impl Iterator<Item = &'a SavedBlockEntity>,
    merged: &FilledSnapshot,
    block_entity_of_state: &[Option<BlockEntityType>],
) -> Vec<SavedBlockEntity> {
    let mut settled: Vec<SavedBlockEntity> = Vec::new();
    for entity in entities {
        match settled
            .iter_mut()
            .find(|held| held.position() == entity.position())
        {
            Some(held) => *held = entity.clone(),
            None => settled.push(entity.clone()),
        }
    }
    settled.retain(|entity| {
        let Some(at) = entity.position() else {
            return false;
        };
        let local = LocalPos::from(at);
        merged
            .slot(at.y)
            .and_then(|slot| merged.sections.get(slot)?.as_ref())
            .is_some_and(|(blocks, _)| {
                block_entity_of_state
                    .get(usize::from(blocks.0.get_local(local).0))
                    .is_some_and(Option::is_some)
            })
    });
    settled
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_block_entity::{SavedBlockEntity, TypedBlockEntity};

    fn saved(typed: TypedBlockEntity) -> SavedBlockEntity {
        SavedBlockEntity::from_typed(typed).unwrap()
    }

    #[test]
    fn negative_columns_colour_like_positive_ones() {
        for x in -6i32..6 {
            for z in -6i32..6 {
                assert_eq!(
                    rank(ColumnPos::new(x, z)),
                    rank(ColumnPos::new(x + 3, z + 3)),
                    "the rank must be periodic in three"
                );
            }
        }
        assert_eq!(rank(ColumnPos::new(-1, -1)), rank(ColumnPos::new(2, 2)));
        assert!((0..9).all(|slot| {
            let col = region_column(ColumnPos::new(0, 0), slot);
            region_slot(ColumnPos::new(0, 0), col) == Some(slot)
        }));
    }

    fn bare(col: ColumnPos) -> FilledSnapshot {
        let layout = ColumnLayout::new(0, 1).expect("one section at zero");
        let heights = ColumnHeights::new(layout.height(), layout.min_y());
        FilledSnapshot {
            col,
            layout,
            sections: vec![None],
            terrain: TerrainHeightmaps::new(heights.clone(), heights),
            maps: ColumnHeightmapSet::new(layout),
            block_entities: Vec::new(),
            entities: Vec::new(),
            ticks: Vec::new(),
        }
    }

    #[test]
    fn a_snapshot_held_by_several_rungs_counts_once() {
        let col = ColumnPos::new(2, 5);
        let mut filled = bare(col);
        filled.sections = vec![Some((
            BlockPalette::from_cells(&[VoxelId(1), VoxelId(2)].repeat(2048))
                .expect("4096 cells fill a section"),
            BiomePalette::default(),
        ))];
        let mut store = StagingStore::default();
        store.insert_filled(filled);
        let alone = store.bytes_held();
        assert!(
            alone > 8192,
            "a section of two block states keeps a full cube, got {alone} bytes"
        );

        for rung in 0..3 {
            assert!(matches!(
                store.carry_or_take_merge(col, rung),
                Some(RungMerge::Carried)
            ));
        }
        assert_eq!(
            store.bytes_held(),
            alone,
            "the rungs that carry the fill share it"
        );

        let mut merged = bare(col);
        merged.sections = vec![None];
        store.insert_staged(col, 1, Arc::new(merged));
        assert!(store.bytes_held() > alone, "a distinct rung adds its bytes");
    }

    #[test]
    fn a_window_is_only_offered_once_all_nine_are_filled() {
        let mut store = StagingStore::default();
        let centre = ColumnPos::new(4, -2);
        for slot in 0..9 {
            assert!(store.region(centre, 0).is_none());
            let col = region_column(centre, slot);
            store.insert_filled(bare(col));
            store.set_stage(col, Stage::Filled);
        }
        let region = store.region(centre, 0).expect("all nine are in the store");
        assert_eq!(region[4].col, centre);
        assert!(store.neighbourhood_reached(centre, Stage::Filled));
        assert!(!store.neighbourhood_reached(centre, Stage::Ran(0)));

        for slot in 0..9 {
            let col = region_column(centre, slot);
            if col != centre {
                store.forget(col);
            }
        }
        assert!(store.region(centre, 0).is_none());
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn a_rung_reads_the_merge_of_the_rung_below_it() {
        let mut store = StagingStore::default();
        let centre = ColumnPos::new(0, 0);
        for slot in 0..9 {
            let col = region_column(centre, slot);
            store.insert_filled(bare(col));
            store.set_stage(col, Stage::Filled);
        }
        assert!(store.region(centre, 0).is_some());
        assert!(
            store.region(centre, 1).is_none(),
            "nobody has merged the rung below yet"
        );

        for slot in 0..9 {
            let col = region_column(centre, slot);
            let mut merged = bare(col);
            merged.sections = vec![None, None];
            store.insert_staged(col, 0, Arc::new(merged));
            store.set_stage(col, Stage::Merged(0));
        }
        let region = store.region(centre, 1).expect("the rung below is merged");
        assert!(
            region.iter().all(|snapshot| snapshot.sections.len() == 2),
            "the second rung reads what the first one left, not the fill"
        );
        assert_eq!(
            store.region(centre, 0).expect("the fill is still there")[4]
                .sections
                .len(),
            1,
            "the fill stays put under the rungs above it"
        );
    }

    #[test]
    fn dropping_a_column_leaves_the_deltas_written_into_it_with_their_writers() {
        let mut store = StagingStore::default();
        let target = ColumnPos::new(0, 0);
        for slot in 0..9 {
            let source = region_column(target, slot);
            store.set_stage(source, Stage::Ran(0));
            store.push_delta(
                source,
                0,
                target,
                ColumnDelta {
                    source_rank: rank(source),
                    writes: vec![(cell_index(0, LocalPos::new(1, 2, 3)), VoxelId(7))],
                    block_entities: Vec::new(),
                    entities: Vec::new(),
                    ticks: Vec::new(),
                },
            );
        }
        assert_eq!(store.deltas(target, 0).len(), 9, "one delta per source");
        assert!(
            store.deltas(target, 1).is_empty(),
            "a rung nobody has run writes nothing"
        );

        store.push_delta(
            target,
            0,
            target,
            ColumnDelta {
                source_rank: rank(target),
                writes: vec![(cell_index(0, LocalPos::new(1, 2, 3)), VoxelId(9))],
                block_entities: Vec::new(),
                entities: Vec::new(),
                ticks: Vec::new(),
            },
        );
        assert_eq!(
            store.deltas(target, 0).len(),
            9,
            "a re-run replaces its delta"
        );

        store.forget(target);
        assert_eq!(store.stage(target), None);
        assert_eq!(
            store.deltas(target, 0).len(),
            8,
            "only the dropped column's own delta went with it"
        );
        for slot in 0..9 {
            let source = region_column(target, slot);
            if source == target {
                continue;
            }
            assert_eq!(
                store.stage(source),
                Some(Stage::Ran(0)),
                "{source:?} still holds what it wrote and owes nothing again"
            );
        }
    }

    #[test]
    fn a_second_delivery_of_one_column_carries_its_block_entities_again() {
        let col = ColumnPos::new(3, -4);
        let mut store = StagingStore::default();
        let mut merged = bare(col);
        merged.block_entities = vec![saved(TypedBlockEntity::Beehive {
            x: 50,
            y: 70,
            z: -60,
            bees: Vec::new(),
        })];
        store.insert_staged(col, 0, Arc::new(merged));

        let first = store.block_entities(col);
        assert_eq!(first.len(), 1);
        assert_eq!(
            store.block_entities(col),
            first,
            "a second delivery replaces the stored column, so it must carry the same block entities"
        );
    }

    #[test]
    fn eviction_drops_a_column_s_block_entities() {
        let mut store = StagingStore::default();
        let col = ColumnPos::new(100, 0);
        let mut merged = bare(col);
        merged.block_entities = vec![saved(TypedBlockEntity::Beehive {
            x: 1600,
            y: 70,
            z: 4,
            bees: Vec::new(),
        })];
        store.insert_staged(col, 0, Arc::new(merged));
        store.set_stage(col, Stage::Merged(0));

        store.forget(col);

        assert!(
            store.block_entities(col).is_empty(),
            "eviction left a halo column's block entities behind"
        );
    }
}
