use crate::ColumnEncoder;
use crate::RegionDiskError;
use crate::column_damage::{ColumnDamage, DamagedColumn, RegionDamage};
use crate::quarantine::{self, CopyFailure};
use mcrs_engine_store::{
    BatchRecord, ChunkVersion, DiskRead, DiskStore, EncodeEnd, Encoding, ForceOutcome,
    RecordDecision, RecordSize, VersionedChunk,
};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mcrs_atomic_file::force_directory;
use mcrs_minecraft_anvil::{
    Chunk, ColumnTicks, PaletteLookup, Properties, SavedBlockTick, SavedFluidTick, Section,
    StoredColumn, StoredSection, StoredTick, parse_chunk_in_slot,
};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_entity::{GeneratedBlockEntity, JigsawFront, apply_load_defaults};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_chunk::{
    BlockLight, ChunkBlocks, ColumnHeights, PalettedContainer, SkyLight, VoxelId, VoxelPalette,
};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, MotionHeightmap, NoLeavesHeightmap, SolidHeightmap, SurfaceHeightmap,
};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_region_file::{
    HeldHeader, MethodRecovery, RecordCompression, RecordPayload, RegionError, RegionErrorKind,
    RegionFile, RegionRecord, SynchronousWrites, external_file_name,
};
use mcrs_minecraft_registries::{Registries, Registry};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation, ResourceLocationBuf, rl};
use mcrs_minecraft_scheduled_tick::TickUrgency;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};
use mcrs_voxel::{LocalPos, RegionPos};
use rustc_hash::FxHashMap;

use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;

const OPEN_REGIONS: usize = 32;

const COPY_RETRY: Duration = Duration::from_secs(60);

const SECTIONS_PER_COLUMN: i32 = 16;

pub fn region_dir(world: &Path, dimension: &ResourceKeyBuf<Dimension>) -> Option<PathBuf> {
    Some(key_dir(world, "dimensions", dimension)?.join("region"))
}

pub fn quarantine_dir(world: &Path, dimension: &ResourceKeyBuf<Dimension>) -> Option<PathBuf> {
    key_dir(world, "quarantine", dimension)
}

fn key_dir(world: &Path, root: &str, dimension: &ResourceKeyBuf<Dimension>) -> Option<PathBuf> {
    if dimension
        .path()
        .split('/')
        .any(|segment| matches!(segment, "" | "." | ".."))
    {
        return None;
    }
    Some(
        world
            .join(root)
            .join(dimension.namespace())
            .join(dimension.path()),
    )
}

pub struct RegionDisk {
    dir: PathBuf,
    layout: ColumnLayout,
    blocks: Blocks,
    registries: Registries,
    open: Vec<(RegionPos, RegionFile)>,
    held: FxHashMap<RegionPos, HeldHeader>,
    durable: FxHashMap<ColumnPos, ChunkVersion>,
    quarantine: Option<PathBuf>,
    copies: FxHashMap<RegionPos, QuarantineCopy>,
    fates: FxHashMap<ColumnPos, ColumnFate>,
    sync: SynchronousWrites,
    compression: RecordCompression,
    unforced: Vec<ForceTarget>,
    failed_forces: Vec<ForceTarget>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ForceTarget {
    Region(RegionPos),
    External(ColumnPos),
    Directory,
}

#[derive(Debug)]
enum QuarantineCopy {
    Made,
    Failed { at: Instant, cause: CopyFailure },
}

struct SavedRecord {
    full: Option<StoredColumn>,
    recovery: Option<MethodRecovery>,
}

enum DecodeFailure {
    Access(RegionDiskError),
    Damage(ColumnDamage),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColumnFate {
    Damaged,
    Quarantined,
    BelowFull,
}

impl RegionDisk {
    pub fn new(dir: PathBuf, layout: ColumnLayout, blocks: Blocks, registries: Registries) -> Self {
        Self {
            dir,
            layout,
            blocks,
            registries,
            open: Vec::new(),
            held: FxHashMap::default(),
            durable: FxHashMap::default(),
            quarantine: None,
            copies: FxHashMap::default(),
            fates: FxHashMap::default(),
            sync: SynchronousWrites::default(),
            compression: RecordCompression::default(),
            unforced: Vec::new(),
            failed_forces: Vec::new(),
        }
    }

    pub fn with_synchronous_writes(mut self, sync: SynchronousWrites) -> Self {
        self.sync = sync;
        self
    }

    pub fn with_record_compression(mut self, compression: RecordCompression) -> Self {
        self.compression = compression;
        self
    }

    #[cfg(test)]
    fn open_regions(&self) -> usize {
        self.open.len()
    }

    pub fn with_quarantine(mut self, quarantine: PathBuf) -> Self {
        self.quarantine = Some(quarantine);
        self
    }

    pub fn encoder(&self) -> ColumnEncoder {
        ColumnEncoder {
            blocks: self.blocks.clone(),
            registries: self.registries.clone(),
            compression: self.compression,
        }
    }

    fn path(&self, region: RegionPos) -> PathBuf {
        self.dir.join(format!("r.{}.{}.mca", region.x, region.z))
    }
}

impl DiskStore for RegionDisk {
    type Key = ColumnPos;
    type Chunk = StoredColumn;
    type Encoded = RecordPayload;
    type Error = RegionDiskError;
    type Region = RegionPos;

    fn region_of(key: ColumnPos) -> RegionPos {
        RegionPos::from(key)
    }

    fn read(&mut self, key: ColumnPos) -> Result<DiskRead<StoredColumn>, Self::Error> {
        let at = RegionPos::from(key);
        if let Some(ColumnFate::Quarantined | ColumnFate::BelowFull) = self.fates.get(&key) {
            return Ok(DiskRead::Missing);
        }
        let Some(region) = self.take_region(at)? else {
            return Ok(DiskRead::Missing);
        };
        let read = match self.decode(key, &region) {
            Ok(read) => read,
            Err(DecodeFailure::Access(error)) => {
                self.release(at, region);
                return Err(error);
            }
            Err(DecodeFailure::Damage(damage)) => return self.quarantine(key, region, damage),
        };
        self.keep_open(at, region);
        let Some(read) = read else {
            return Ok(DiskRead::Missing);
        };
        let Some(chunk) = read.full else {
            self.fates.insert(key, ColumnFate::BelowFull);
            return Ok(DiskRead::Missing);
        };
        let chunk = VersionedChunk {
            version: self.durable.get(&key).copied().unwrap_or_default(),
            chunk,
        };
        let Some(recovery) = read.recovery else {
            return Ok(DiskRead::Found(chunk));
        };
        tracing::warn!(
            ?key,
            stub = ?recovery.stub,
            selected = ?recovery.selected,
            "an external column file has another compression than its stub, the column loads with the compression of its bytes and is written again"
        );
        Ok(DiskRead::Recovered(chunk))
    }

    fn record_decision(
        &self,
        key: ColumnPos,
        column: &VersionedChunk<StoredColumn>,
    ) -> RecordDecision {
        if self
            .durable
            .get(&key)
            .is_some_and(|durable| *durable > column.version)
        {
            return RecordDecision::Skip;
        }
        match self.fates.get(&key) {
            Some(ColumnFate::BelowFull) if column.chunk.status != ChunkStatus::Full => {
                RecordDecision::Skip
            }
            _ => RecordDecision::Write,
        }
    }

    fn encode(
        &mut self,
        key: ColumnPos,
        column: &StoredColumn,
        _: impl FnOnce() -> EncodeEnd<RecordPayload, RegionDiskError>,
    ) -> Encoding<RecordPayload, RegionDiskError> {
        Encoding::Done(self.encoder().encode(key, column))
    }

    fn record_size(&self, payload: &RecordPayload) -> RecordSize {
        if payload.is_external() {
            RecordSize::Alone
        } else {
            RecordSize::Bytes(payload.record_bytes())
        }
    }

    fn write_batch<'a>(
        &mut self,
        records: impl IntoIterator<Item = BatchRecord<'a, ColumnPos, RecordPayload>, IntoIter: Clone>,
    ) -> Result<(), Self::Error> {
        let records = records.into_iter();
        let Some(first) = records.clone().next() else {
            return Ok(());
        };
        self.write_columns(RegionPos::from(first.key), records.clone())?;
        for record in records {
            self.fates.remove(&record.key);
            self.durable.insert(record.key, record.version);
        }
        Ok(())
    }

    fn begin_flush(&mut self) {
        self.copies
            .retain(|_, copy| matches!(copy, QuarantineCopy::Made));
    }

    fn force_next(&mut self) -> ForceOutcome<Self::Error> {
        let Some(target) = self.unforced.pop() else {
            for target in self.failed_forces.drain(..) {
                if !self.unforced.contains(&target) {
                    self.unforced.push(target);
                }
            }
            return ForceOutcome::NothingLeft;
        };
        match self.force(target) {
            Ok(()) => ForceOutcome::Forced,
            Err(source) => {
                self.failed_forces.push(target);
                ForceOutcome::Failed(RegionDiskError::Anvil(RegionError {
                    path: self.target_path(target),
                    kind: RegionErrorKind::Io(source),
                }))
            }
        }
    }
}

impl RegionDisk {
    fn decode(
        &self,
        key: ColumnPos,
        region: &RegionFile,
    ) -> Result<Option<SavedRecord>, DecodeFailure> {
        let Some(biomes) = self.registries.registry::<BiomeFile>() else {
            return Err(DecodeFailure::Access(RegionDiskError::NoBiomes));
        };
        let absent_biome = biomes
            .by_name(rl!("minecraft:plains"))
            .and_then(|id| id.narrow().ok())
            .unwrap_or_default();
        let is_structure = |id: ResourceLocation<'_>| {
            self.registries
                .id_of(rl!("minecraft:worldgen/structure"), id)
                .is_some()
        };
        let read = region.read_record(key, |nbt| {
            let mut blocks = CorpusBlockStates(&self.blocks);
            let mut biomes = RegistryBiomes(biomes);
            parse_chunk_in_slot(key, nbt, &mut blocks, &mut biomes, is_structure)
        });
        let read = read.map_err(|RegionError { path, kind }| match kind {
            RegionErrorKind::Io(source) => {
                let kind = RegionErrorKind::Io(source);
                DecodeFailure::Access(RegionError { path, kind }.into())
            }
            damage => DecodeFailure::Damage(ColumnDamage::Record(damage)),
        })?;
        let Some(read) = read else {
            return Ok(None);
        };
        let full = (read.value.status == ChunkStatus::Full)
            .then(|| stored(read.value, self.layout, &self.blocks, absent_biome))
            .transpose()
            .map_err(|error| DecodeFailure::Damage(ColumnDamage::Content(Box::new(error))))?;
        Ok(Some(SavedRecord {
            full,
            recovery: read.recovery,
        }))
    }

    fn quarantine(
        &mut self,
        key: ColumnPos,
        region: RegionFile,
        damage: ColumnDamage,
    ) -> Result<DiskRead<StoredColumn>, RegionDiskError> {
        let at = RegionPos::from(key);
        let damage = RegionDamage(vec![DamagedColumn {
            column: key,
            damage,
        }]);
        let copied = self.copy_to_quarantine(at, &region, damage);
        self.release(at, region);
        match copied {
            Ok(damage) => {
                self.give_up(damage);
                Ok(DiskRead::Missing)
            }
            Err(error) => {
                self.fates.insert(key, ColumnFate::Damaged);
                Err(error)
            }
        }
    }

    fn give_up(&mut self, damage: RegionDamage) {
        for damaged in damage.0 {
            tracing::error!(
                "a damaged column is given up, only the quarantine copy keeps it, {damaged}"
            );
            self.fates.insert(damaged.column, ColumnFate::Quarantined);
        }
    }

    fn overwritten_damage(
        &self,
        region: &RegionFile,
        written: impl Iterator<Item = ColumnPos>,
    ) -> Result<RegionDamage, RegionDiskError> {
        let mut damage: Vec<DamagedColumn> = region
            .damaged_slots()
            .filter(|(column, _)| self.fates.get(column) != Some(&ColumnFate::Quarantined))
            .map(|(column, kind)| DamagedColumn {
                column,
                damage: ColumnDamage::Record(kind.widen()),
            })
            .collect();
        let known = written.filter(|column| self.fates.get(column) == Some(&ColumnFate::Damaged));
        for column in known {
            if damage.iter().any(|listed| listed.column == column) {
                continue;
            }
            match self.decode(column, region) {
                Ok(_) => {}
                Err(DecodeFailure::Damage(found)) => damage.push(DamagedColumn {
                    column,
                    damage: found,
                }),
                Err(DecodeFailure::Access(error)) => return Err(error),
            }
        }
        Ok(RegionDamage(damage))
    }

    fn copy_to_quarantine(
        &mut self,
        at: RegionPos,
        region: &RegionFile,
        damage: RegionDamage,
    ) -> Result<RegionDamage, RegionDiskError> {
        if damage.0.is_empty() {
            return Ok(damage);
        }
        let copied = match (self.copies.get(&at), self.quarantine.as_deref()) {
            (Some(QuarantineCopy::Made), _) => return Ok(damage),
            (
                Some(&QuarantineCopy::Failed {
                    at: failed_at,
                    cause,
                }),
                _,
            ) if failed_at.elapsed() < COPY_RETRY => {
                return Err(RegionDiskError::CopyPaused { region: at, cause });
            }
            (_, Some(root)) => {
                quarantine::quarantine_region(root, region, &damage).map_err(CopyFailure::from)
            }
            (_, None) => Err(CopyFailure::NoDirectory),
        };
        match copied {
            Ok(copy) => {
                tracing::error!(
                    region = ?at,
                    copy = %copy.display(),
                    "a region is damaged and was copied to quarantine, {damage}"
                );
                self.copies.insert(at, QuarantineCopy::Made);
                Ok(damage)
            }
            Err(cause) => {
                self.copies.insert(
                    at,
                    QuarantineCopy::Failed {
                        at: Instant::now(),
                        cause,
                    },
                );
                Err(RegionDiskError::Quarantine {
                    region: at,
                    damage,
                    cause,
                })
            }
        }
    }

    fn keep_open(&mut self, at: RegionPos, region: RegionFile) {
        if self.open.len() >= OPEN_REGIONS {
            let (oldest, closed) = self.open.remove(0);
            self.release(oldest, closed);
        }
        self.open.push((at, region));
    }

    fn release(&mut self, at: RegionPos, region: RegionFile) {
        if region.has_failed_records() {
            self.held.insert(at, HeldHeader::from(region));
        }
    }

    fn take_region(&mut self, at: RegionPos) -> Result<Option<RegionFile>, RegionError> {
        if let Some(index) = self.open.iter().position(|(open_at, _)| *open_at == at) {
            let (_, region) = self.open.remove(index);
            return Ok(region.exists().then_some(region));
        }
        let opened = match self.held.get(&at) {
            Some(held) => held.reopen(),
            None => RegionFile::open(self.path(at)),
        };
        let region = match opened {
            Ok(region) => Some(region),
            Err(error) if error.is_not_found() => None,
            Err(error) => return Err(error),
        };
        self.held.remove(&at);
        Ok(region)
    }

    fn write_columns<'a>(
        &mut self,
        at: RegionPos,
        records: impl Iterator<Item = BatchRecord<'a, ColumnPos, RecordPayload>> + Clone,
    ) -> Result<(), RegionDiskError> {
        std::fs::create_dir_all(&self.dir).map_err(|source| RegionError {
            path: self.dir.clone(),
            kind: RegionErrorKind::Io(source),
        })?;
        let mut region = self
            .take_region(at)?
            .unwrap_or_else(|| RegionFile::create(at, self.path(at)));
        let copied = self
            .overwritten_damage(&region, records.clone().map(|record| record.key))
            .and_then(|damage| self.copy_to_quarantine(at, &region, damage));
        let written = copied.and_then(|damage| {
            let records = records.clone().map(|record| RegionRecord {
                pos: record.key,
                payload: record.encoded,
            });
            Ok((region.write_batch(records, self.sync)?, damage))
        });
        let (written, damage) = match written {
            Ok(written) => written,
            Err(error) => {
                self.release(at, region);
                return Err(error);
            }
        };
        self.keep_open(at, region);
        self.give_up(damage);
        for error in &written.failed_deletes {
            tracing::warn!(%error, "a stale external column file was not deleted, a later record write of its column deletes it");
        }
        let unforced = written.unforced;
        for record in records {
            let external = unforced.external_file && record.encoded.is_external();
            self.note_unforced(ForceTarget::External(record.key), external);
        }
        self.note_unforced(ForceTarget::Region(at), unforced.region_file);
        self.note_unforced(ForceTarget::Directory, unforced.directory);
        Ok(())
    }

    fn note_unforced(&mut self, target: ForceTarget, pending: bool) {
        let listed = self.unforced.contains(&target);
        if pending && !listed {
            self.unforced.push(target);
        } else if !pending && listed && matches!(target, ForceTarget::External(_)) {
            self.unforced.retain(|listed| *listed != target);
        }
    }

    fn target_path(&self, target: ForceTarget) -> PathBuf {
        match target {
            ForceTarget::Region(at) => self.path(at),
            ForceTarget::External(key) => self.dir.join(external_file_name(key)),
            ForceTarget::Directory => self.dir.clone(),
        }
    }

    fn force(&self, target: ForceTarget) -> std::io::Result<()> {
        let path = self.target_path(target);
        match target {
            ForceTarget::Directory => force_directory(&path),
            ForceTarget::Region(_) | ForceTarget::External(_) => {
                match std::fs::OpenOptions::new().write(true).open(&path) {
                    Ok(file) => file.sync_all(),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Err(error) => Err(error),
                }
            }
        }
    }
}

impl fmt::Debug for RegionDisk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegionDisk")
            .field("dir", &self.dir)
            .field("open", &self.open.len())
            .finish()
    }
}

pub struct CorpusBlockStates<'a>(pub &'a BlockDefinitions);

impl PaletteLookup<VoxelId> for CorpusBlockStates<'_> {
    fn resolve(&mut self, name: &str, properties: Properties<'_>) -> Option<VoxelId> {
        let block = self.0.block(name)?;
        let mut id = block.default_state_id;
        for (property, text) in properties.iter() {
            id = block.with_text(id, property, text)?;
        }
        Some(VoxelId::from(id))
    }
}

pub struct RegistryBiomes<'a>(pub &'a Registry<BiomeFile>);

impl PaletteLookup<u8> for RegistryBiomes<'_> {
    fn resolve(&mut self, name: &str, _properties: Properties<'_>) -> Option<u8> {
        let name = ResourceLocationBuf::read(name).ok()?;
        self.0.by_name(&name).and_then(|id| id.narrow().ok())
    }
}

fn stored_blocks(
    blocks: Option<PalettedContainer<VoxelId, { SectionPos::SIZE }>>,
) -> Result<ChunkBlocks, RegionDiskError> {
    let container = blocks.unwrap_or(PalettedContainer::Homogeneous(VoxelId(0)));
    let state = |voxel: VoxelId| {
        BlockStateId::checked(voxel.0, usize::MAX).ok_or(RegionDiskError::UnknownBlock(voxel.0))
    };
    if let PalettedContainer::Homogeneous(voxel) = container {
        return Ok(ChunkBlocks::new(VoxelPalette::homogeneous(state(voxel)?)));
    }
    let mut cells = Vec::with_capacity(LocalPos::COUNT);
    for y in 0..SectionPos::SIZE {
        for z in 0..SectionPos::SIZE {
            for x in 0..SectionPos::SIZE {
                let voxel = container.get(x, y, z).ok_or(RegionDiskError::Container)?;
                cells.push(state(voxel)?);
            }
        }
    }
    Ok(ChunkBlocks::new(
        VoxelPalette::from_cells(&cells).ok_or(RegionDiskError::Container)?,
    ))
}

fn stored(
    chunk: Chunk,
    layout: ColumnLayout,
    blocks: &Blocks,
    absent_biome: u8,
) -> Result<StoredColumn, RegionDiskError> {
    if !chunk.decode_report.is_clean() {
        tracing::warn!(
            column = ?chunk.pos,
            report = ?chunk.decode_report,
            "entries of the column did not decode and are dropped from its next write"
        );
    }
    let ticks = ticks_of(chunk.block_ticks, chunk.fluid_ticks);
    let mut sections = chunk.sections;
    sections.retain(|section| section.block_states.is_some());
    sections.sort_by_key(|section| section.y);
    let min_section_y = sections.first().map_or(0, |section| i32::from(section.y));
    let subsequent_y = sections.last().map_or(0, |section| i32::from(section.y)) + 1;
    let height = u32::try_from((subsequent_y - min_section_y).max(0) * SECTIONS_PER_COLUMN)
        .unwrap_or_default();
    let base = min_section_y * SECTIONS_PER_COLUMN;
    let heights = |raw: &Option<Vec<i64>>| {
        raw.as_deref()
            .and_then(|raw| ColumnHeights::from_raw(height, base, raw))
            .ok_or(RegionDiskError::MissingHeightmaps)
    };
    let saved_heightmaps = ColumnHeightmapSet {
        surface: SurfaceHeightmap(heights(&chunk.heightmaps.world_surface)?),
        solid: SolidHeightmap(heights(&chunk.heightmaps.ocean_floor)?),
        motion: MotionHeightmap(heights(&chunk.heightmaps.motion_blocking)?),
        no_leaves: NoLeavesHeightmap(heights(&chunk.heightmaps.motion_blocking_no_leaves)?),
    };
    let mut heightmaps = ColumnHeightmapSet::new(layout);
    heightmaps.raise_to(&saved_heightmaps);
    let mut column = StoredColumn::new(chunk.status, layout.min_section_y(), heightmaps);
    column.is_light_on = chunk.is_light_on;
    column.inhabited_time = chunk.inhabited_time;
    column.last_update = chunk.last_update;
    column.sections = dense_sections(sections, layout, absent_biome)?;
    for mut compound in chunk.block_entities {
        let Some(kind) = compound.get_string("id").and_then(BlockEntityType::read) else {
            column.unknown_block_entities.push(compound);
            continue;
        };
        let front = jigsaw_front(&column, chunk.pos, blocks, &compound);
        apply_load_defaults(kind, &mut compound, front);
        if GeneratedBlockEntity::kind_of(kind.as_static_str()).is_some() {
            column
                .block_entities
                .push(GeneratedBlockEntity::from_compound(&compound)?);
        } else {
            column.unknown_block_entities.push(compound);
        }
    }
    column.retrogen = chunk.retrogen;
    column.ticks = ticks;
    column.structures = chunk.structures;
    column.post_processing = chunk.post_processing;
    column.upgrade_data = chunk.upgrade_data;
    column.blending_data = chunk.blending_data;
    Ok(column)
}

fn jigsaw_front(
    column: &StoredColumn,
    pos: ColumnPos,
    blocks: &Blocks,
    compound: &NbtCompound,
) -> JigsawFront {
    let (Some(x), Some(y), Some(z)) = (
        compound.get_int("x"),
        compound.get_int("y"),
        compound.get_int("z"),
    ) else {
        return JigsawFront::default();
    };
    let Some(state) = column.block_state(pos, BlockPos::new(x, y, z)) else {
        return JigsawFront::default();
    };
    match blocks
        .owner(state)
        .and_then(|block| block.value_of(state, "orientation"))
    {
        Some(PropertyValue::Str(orientation)) => JigsawFront::of_orientation(orientation),
        _ => JigsawFront::default(),
    }
}

fn dense_sections(
    sections: Vec<Section>,
    layout: ColumnLayout,
    absent_biome: u8,
) -> Result<Vec<StoredSection>, RegionDiskError> {
    let mut sections = sections.into_iter().peekable();
    layout
        .section_ys()
        .map(|y| {
            while sections
                .next_if(|section| i32::from(section.y) < y)
                .is_some()
            {}
            let section = sections.next_if(|section| i32::from(section.y) == y);
            let Some(section) = section else {
                return Ok(StoredSection::new(
                    stored_blocks(None)?,
                    VoxelPalette::homogeneous(absent_biome),
                    None,
                    None,
                ));
            };
            Ok(StoredSection::new(
                stored_blocks(section.block_states)?,
                VoxelPalette(
                    section
                        .biomes
                        .unwrap_or(PalettedContainer::Homogeneous(absent_biome)),
                ),
                section.block_light.map(|light| {
                    BlockLight(mcrs_minecraft_chunk::LightStorage::from_nibbles(&light))
                }),
                section.sky_light.map(|light| {
                    SkyLight(mcrs_minecraft_chunk::LightStorage::from_nibbles(&light))
                }),
            ))
        })
        .collect()
}

fn ticks_of(block: Vec<SavedBlockTick>, fluid: Vec<SavedFluidTick>) -> ColumnTicks {
    fn stored_tick<T>(pos: BlockPos, kind: T, delay: i32, priority: i32) -> StoredTick<T> {
        StoredTick::new(pos, kind, delay, TickUrgency::from_saved(priority))
    }
    ColumnTicks::new(
        block
            .into_iter()
            .map(|tick| stored_tick(tick.pos, tick.kind.id(), tick.delay, tick.priority))
            .collect(),
        fluid
            .into_iter()
            .map(|tick| stored_tick(tick.pos, tick.kind.id(), tick.delay, tick.priority))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column_encoder::{chunk_of, heightmaps_of, intern_biomes, intern_blocks};
    use mcrs_engine_store::{ChunkVersion, DiskStore};
    use mcrs_minecraft_anvil::PaletteNames;
    use mcrs_minecraft_block_key::block_keys::Block;
    use mcrs_minecraft_block_key::fluid_keys::Fluid;
    use mcrs_minecraft_chunk::{LightStorage, VoxelPalette};
    use mcrs_minecraft_region_file::SECTOR_BYTES;
    use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
    use mcrs_voxel::BlockPos;
    use std::path::Path;

    fn temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("mcrs-region-disk-{}-{name}", std::process::id()))
    }

    fn write(
        disk: &mut RegionDisk,
        key: ColumnPos,
        chunk: VersionedChunk<StoredColumn>,
    ) -> Result<(), RegionDiskError> {
        if disk.record_decision(key, &chunk) == RecordDecision::Skip {
            return Ok(());
        }
        let payload = disk.encoder().encode(key, &chunk.chunk)?;
        disk.write_batch([BatchRecord {
            key,
            version: chunk.version,
            encoded: &payload,
        }])
    }

    fn read_back(disk: &mut RegionDisk, key: ColumnPos) -> StoredColumn {
        disk.read(key).unwrap().chunk().unwrap().chunk
    }

    fn full_maps() -> ColumnHeightmapSet {
        let mut maps = ColumnHeightmapSet::new(one_section());
        for map in [
            &mut maps.surface.0,
            &mut maps.solid.0,
            &mut maps.motion.0,
            &mut maps.no_leaves.0,
        ] {
            for z in 0..16 {
                for x in 0..16 {
                    map.set(x, z, 16);
                }
            }
        }
        maps
    }

    fn one_section() -> ColumnLayout {
        ColumnLayout::new(0, 1).expect("a column extent")
    }

    fn column(block: Block, biome: u8, status: ChunkStatus) -> StoredColumn {
        let blocks = test_corpus().0.clone();
        let state = blocks.default_state_of(block.id());
        let mut column = StoredColumn::new(status, 0, full_maps());
        column.is_light_on = true;
        column.inhabited_time = 12;
        column.last_update = 34;
        column.sections = vec![StoredSection::new(
            ChunkBlocks::new(VoxelPalette::homogeneous(state)),
            VoxelPalette::homogeneous(biome),
            Some(BlockLight(LightStorage::Uniform(15))),
            Some(SkyLight(LightStorage::Uniform(7))),
        )];
        column
    }

    fn a_column_written_to_a_region_reads_back_and_keeps_its_neighbour() {
        let dir = temp_dir("round_trip");
        let _ = std::fs::remove_dir_all(&dir);
        let blocks = test_corpus().0.clone();
        let registries = test_registries().clone();
        let biome = registries
            .registry::<BiomeFile>()
            .and_then(|registry| registry.iter().next())
            .and_then(|(id, _, _)| id.narrow().ok())
            .expect("the test corpus has a biome");
        let first = ColumnPos::new(-1, -1);
        let second = ColumnPos::new(-1, -2);
        let mut disk = RegionDisk::new(
            dir.clone(),
            one_section(),
            blocks.clone(),
            registries.clone(),
        );
        let stone = VersionedChunk {
            version: ChunkVersion::default(),
            chunk: column(Block::Stone, biome, ChunkStatus::Full),
        };
        let dirt = VersionedChunk {
            version: ChunkVersion::default(),
            chunk: column(Block::Dirt, biome, ChunkStatus::Full),
        };
        write(&mut disk, first, stone).unwrap();
        write(&mut disk, second, dirt).unwrap();

        assert!(dir.join("r.-1.-1.mca").is_file());
        let mut disk = RegionDisk::new(dir.clone(), one_section(), blocks, registries);
        let read = read_back(&mut disk, first);
        assert_eq!(read.status, ChunkStatus::Full);
        assert_eq!(read.inhabited_time, 12);
        assert_eq!(read.last_update, 34);
        assert!(read.is_light_on);
        assert_eq!(
            read.sections[0].blocks.get_cell(0, 0, 0),
            Some(test_corpus().0.default_state_of(Block::Stone.id()))
        );
        let maps = read.heightmaps;
        for map in [
            &maps.surface.0,
            &maps.solid.0,
            &maps.motion.0,
            &maps.no_leaves.0,
        ] {
            assert_eq!(map.get(3, 5), 16);
        }
        assert_eq!(
            read.sections[0]
                .block_light
                .as_ref()
                .map(|light| light.0.get(0, 0, 0)),
            Some(15)
        );
        assert_eq!(
            read.sections[0]
                .sky_light
                .as_ref()
                .map(|light| light.0.get(0, 0, 0)),
            Some(7)
        );
        let neighbour = read_back(&mut disk, second);
        assert_eq!(
            neighbour.sections[0].blocks.get_cell(0, 0, 0),
            Some(test_corpus().0.default_state_of(Block::Dirt.id()))
        );
        assert!(disk.read(ColumnPos::new(0, 0)).unwrap().chunk().is_none());
        let _ = std::fs::remove_dir_all(Path::new(&dir));
    }

    fn a_default_state_is_written_as_a_bare_id_and_any_other_with_all_its_properties() {
        use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
        use mcrs_minecraft_nbt::nbt_tag::NbtTag;

        let dir = temp_dir("palette_shape");
        let _ = std::fs::remove_dir_all(&dir);
        let blocks = test_corpus().0.clone();
        let registries = test_registries().clone();
        let log = blocks
            .block("minecraft:oak_log")
            .expect("oak_log is in the corpus");
        let rotated = log
            .with_text(log.default_state_id, "axis", "x")
            .expect("oak_log has an axis");
        let mut cells = vec![log.default_state_id; LocalPos::COUNT];
        cells[1] = rotated;
        let mut column = column(Block::Stone, 0, ChunkStatus::Full);
        column.sections[0].blocks = ChunkBlocks::new(VoxelPalette::from_cells(&cells).unwrap());
        column.sections[0].biomes = VoxelPalette::homogeneous(
            registries
                .registry::<BiomeFile>()
                .and_then(|registry| registry.iter().next())
                .and_then(|(id, _, _)| id.narrow().ok())
                .expect("the test corpus has a biome"),
        );
        let mut disk = RegionDisk::new(dir.clone(), one_section(), blocks, registries);
        let at = ColumnPos::new(0, 0);
        write(
            &mut disk,
            at,
            VersionedChunk {
                version: ChunkVersion::default(),
                chunk: column,
            },
        )
        .unwrap();

        let region = mcrs_minecraft_region_file::RegionFile::open(dir.join("r.0.0.mca")).unwrap();
        let bytes = region.read_nbt(at).unwrap().unwrap();
        let root: NbtCompound =
            mcrs_minecraft_nbt_serde::from_bytes(std::io::Cursor::new(&bytes[..])).unwrap();
        let sections = root.get_list("sections").unwrap();
        let section = sections[0].extract_compound().unwrap();
        let palette = section
            .get_compound("block_states")
            .unwrap()
            .get_list("palette")
            .unwrap();
        let mut bare = Vec::new();
        let mut states = Vec::new();
        for entry in palette {
            match entry {
                NbtTag::String(id) => bare.push(id.as_str()),
                NbtTag::Compound(state) => states.push(state),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(bare, ["minecraft:oak_log"]);
        let [state] = states.as_slice() else {
            panic!("{states:?}");
        };
        assert_eq!(state.get_string("id"), Some("minecraft:oak_log"));
        let properties = state.get_compound("properties").unwrap();
        assert_eq!(properties.get_string("axis"), Some("x"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn full_chunk_with_maps(keys: &[&str]) -> Chunk {
        use mcrs_minecraft_core::VERSION;
        use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
        use mcrs_minecraft_nbt::nbt_tag::NbtTag;

        let mut root = NbtCompound::new();
        root.put_int("DataVersion", VERSION.world_version);
        root.put_int("xPos", 0);
        root.put_int("zPos", 0);
        root.put_string("status", "minecraft:full".to_owned());
        let mut heightmaps = NbtCompound::new();
        for key in keys {
            heightmaps.put(
                key,
                NbtTag::LongArray(vec![
                    0;
                    ColumnHeights::new(
                        core::num::NonZeroU32::new(16).unwrap(),
                        0
                    )
                    .raw_longs()
                    .len()
                ]),
            );
        }
        root.put_component("Heightmaps", heightmaps);
        let mut bytes = Vec::new();
        mcrs_minecraft_nbt_serde::to_bytes(&root, &mut bytes).unwrap();
        let (mut blocks, mut biomes) = (PaletteNames::new(), PaletteNames::new());
        mcrs_minecraft_anvil::parse_chunk(&bytes, &mut blocks, &mut biomes, |_| true).unwrap()
    }

    fn a_full_column_with_world_generation_heightmaps_loads_and_ignores_them() {
        let chunk = full_chunk_with_maps(&[
            "WORLD_SURFACE_WG",
            "OCEAN_FLOOR_WG",
            "WORLD_SURFACE",
            "OCEAN_FLOOR",
            "MOTION_BLOCKING",
            "MOTION_BLOCKING_NO_LEAVES",
        ]);
        assert!(stored(chunk, one_section(), &test_corpus().0, 0).is_ok());
    }

    fn a_full_column_without_its_four_heightmaps_does_not_load() {
        let chunk = full_chunk_with_maps(&["WORLD_SURFACE_WG", "OCEAN_FLOOR_WG", "WORLD_SURFACE"]);
        assert!(matches!(
            stored(chunk, one_section(), &test_corpus().0, 0),
            Err(RegionDiskError::MissingHeightmaps)
        ));
    }

    fn unknown_block_entities_and_structures_round_trip() {
        use mcrs_minecraft_anvil::{BlendingData, ChunkStructures, StructureStart};
        use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
        use mcrs_minecraft_resource::ResourceLocationBuf;
        use mcrs_minecraft_scheduled_tick::TickUrgency;
        use std::collections::BTreeSet;

        let dir = temp_dir("extras");
        let _ = std::fs::remove_dir_all(&dir);
        let mut raw = NbtCompound::new();
        raw.put_string("id", "test:unknown".to_owned());
        raw.put_int("x", 1);
        raw.put_int("y", 2);
        raw.put_int("z", 3);
        let id = ResourceLocationBuf::read("minecraft:igloo").unwrap();
        let piece = mcrs_minecraft_structure_piece::piece::SavedPiece::BuriedTreasure {
            bounds: [0, 1, 2, 3, 4, 5],
            orientation: -1,
            gen_depth: 0,
        };
        let mut structures = ChunkStructures::default();
        structures.starts.insert(
            id.clone(),
            StructureStart {
                references: 1,
                pieces: vec![piece],
            },
        );
        structures
            .references
            .insert(id, BTreeSet::from([ColumnPos::new(4, 5)]));
        let mut chunk = column(Block::Stone, biome(), ChunkStatus::Full);
        chunk.unknown_block_entities.push(raw);
        let spawner =
            GeneratedBlockEntity::mob_spawner(BlockPos::new(7, 8, 9), "minecraft:cave_spider");
        chunk.block_entities.push(spawner);
        chunk.structures = structures;
        chunk.post_processing = vec![vec![5], Vec::new()];
        chunk.upgrade_data.sides = 3;
        chunk.blending_data = Some(BlendingData {
            min_section: -4,
            max_section: 20,
            heights: None,
        });
        chunk.ticks.block.push(StoredTick::new(
            BlockPos::new(3, 5, 4),
            Block::Stone.id(),
            -2,
            TickUrgency::High,
        ));
        chunk.ticks.fluid.push(StoredTick::new(
            BlockPos::new(5, 6, 7),
            Fluid::Water.id(),
            9,
            TickUrgency::Low,
        ));

        let written = chunk.clone();
        let blocks = test_corpus().0.clone();
        let registries = test_registries().clone();
        let mut disk = RegionDisk::new(
            dir.clone(),
            one_section(),
            blocks.clone(),
            registries.clone(),
        );
        write(
            &mut disk,
            ColumnPos::new(0, 0),
            VersionedChunk {
                version: ChunkVersion::default(),
                chunk,
            },
        )
        .unwrap();

        let mut disk = RegionDisk::new(dir.clone(), one_section(), blocks, registries);
        let read = read_back(&mut disk, ColumnPos::new(0, 0));
        assert_eq!(read.unknown_block_entities, written.unknown_block_entities);
        assert_eq!(read.block_entities, written.block_entities);
        assert_eq!(read.structures, written.structures);
        assert_eq!(read.post_processing, written.post_processing);
        assert_eq!(read.upgrade_data.sides, written.upgrade_data.sides);
        assert_eq!(read.blending_data, written.blending_data);
        assert_eq!(read.ticks, written.ticks);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn disk_in(dir: PathBuf) -> RegionDisk {
        RegionDisk::new(
            dir,
            one_section(),
            test_corpus().0.clone(),
            test_registries().clone(),
        )
    }

    fn disk_with_quarantine(dir: &Path) -> RegionDisk {
        disk_in(dir.join("region")).with_quarantine(dir.join("quarantine"))
    }

    fn biome() -> u8 {
        test_registries()
            .registry::<BiomeFile>()
            .and_then(|registry| registry.iter().next())
            .and_then(|(id, _, _)| id.narrow().ok())
            .expect("the test corpus has a biome")
    }

    fn a_damaged_region_is_copied_before_a_new_column_replaces_it() {
        let dir = temp_dir("quarantine");
        let _ = std::fs::remove_dir_all(&dir);
        let pos = ColumnPos::new(0, 0);
        let mut disk = disk_with_quarantine(&dir);
        write(
            &mut disk,
            pos,
            VersionedChunk {
                version: ChunkVersion::default(),
                chunk: column(Block::Stone, biome(), ChunkStatus::Full),
            },
        )
        .unwrap();
        let region = dir.join("region/r.0.0.mca");
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&region)
            .unwrap();
        file.set_len(2 * SECTOR_BYTES as u64).unwrap();
        drop(file);

        let mut disk = disk_with_quarantine(&dir);
        assert!(disk.read(pos).unwrap().chunk().is_none());
        let attempt = dir.join("quarantine/r.0.0/attempt-1");
        assert!(attempt.join("r.0.0.mca").is_file());
        assert!(attempt.join("report.txt").is_file());
        assert!(disk.read(pos).unwrap().chunk().is_none());
        assert!(!dir.join("quarantine/r.0.0/attempt-2").exists());

        write(
            &mut disk,
            pos,
            VersionedChunk {
                version: ChunkVersion::default(),
                chunk: column(Block::Dirt, biome(), ChunkStatus::Full),
            },
        )
        .unwrap();
        let read = read_back(&mut disk, pos);
        assert_eq!(
            read.sections[0].blocks.get_cell(0, 0, 0),
            Some(test_corpus().0.default_state_of(Block::Dirt.id()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_column_of_another_version_is_quarantined() {
        use mcrs_minecraft_nbt::Nbt;
        use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
        use mcrs_minecraft_region_file::RegionFile;

        let dir = temp_dir("old_version");
        let _ = std::fs::remove_dir_all(&dir);
        let pos = ColumnPos::new(0, 0);
        let mut root = NbtCompound::new();
        root.put_int("DataVersion", 1);
        root.put_int("xPos", 0);
        root.put_int("zPos", 0);
        root.put_int("yPos", 0);
        root.put_string("status", "minecraft:full".to_owned());
        let bytes = Nbt::new(String::new(), root).write().unwrap();
        let region_dir = dir.join("region");
        std::fs::create_dir_all(&region_dir).unwrap();
        let path = region_dir.join("r.0.0.mca");
        RegionFile::create(RegionPos::new(0, 0), &path)
            .write_record(
                pos,
                &RecordPayload::compress(&bytes, RecordCompression::Zlib).unwrap(),
                SynchronousWrites::Off,
            )
            .unwrap();

        let mut disk = disk_with_quarantine(&dir);
        assert!(disk.read(pos).unwrap().chunk().is_none());
        assert!(dir.join("quarantine/r.0.0/attempt-1/r.0.0.mca").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_column_that_is_not_full_reads_as_missing_and_keeps_its_bytes() {
        let dir = temp_dir("not_full");
        let _ = std::fs::remove_dir_all(&dir);
        let pos = ColumnPos::new(0, 0);
        let mut disk = disk_with_quarantine(&dir);
        write(
            &mut disk,
            pos,
            versioned(Block::Stone, ChunkStatus::NoiseBiomes),
        )
        .unwrap();
        let region = dir.join("region/r.0.0.mca");
        let saved = std::fs::read(&region).unwrap();

        let mut disk = disk_with_quarantine(&dir);
        assert!(disk.read(pos).unwrap().chunk().is_none());
        assert!(!dir.join("quarantine").exists());
        write(
            &mut disk,
            pos,
            versioned(Block::Dirt, ChunkStatus::NoiseBiomes),
        )
        .unwrap();
        assert_eq!(std::fs::read(&region).unwrap(), saved);

        write(&mut disk, pos, versioned(Block::Dirt, ChunkStatus::Full)).unwrap();
        let read = read_back(&mut disk, pos);
        assert_eq!(read.status, ChunkStatus::Full);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn versioned(block: Block, status: ChunkStatus) -> VersionedChunk<StoredColumn> {
        VersionedChunk {
            version: ChunkVersion::default(),
            chunk: column(block, biome(), status),
        }
    }

    fn a_bad_column_does_not_hide_its_neighbour() {
        use mcrs_minecraft_nbt::Nbt;
        use mcrs_minecraft_nbt::nbt_tag::NbtCompound;

        let dir = temp_dir("bad_column");
        let _ = std::fs::remove_dir_all(&dir);
        let bad = ColumnPos::new(0, 0);
        let good = ColumnPos::new(1, 0);
        let mut disk = disk_with_quarantine(&dir);
        write(&mut disk, bad, versioned(Block::Stone, ChunkStatus::Full)).unwrap();
        write(&mut disk, good, versioned(Block::Dirt, ChunkStatus::Full)).unwrap();
        let path = dir.join("region/r.0.0.mca");
        let mut root = NbtCompound::new();
        root.put_int("DataVersion", 1);
        let damaged = Nbt::new(String::new(), root).write().unwrap();
        RegionFile::open(&path)
            .unwrap()
            .write_record(
                bad,
                &RecordPayload::compress(&damaged, RecordCompression::Zlib).unwrap(),
                SynchronousWrites::Off,
            )
            .unwrap();

        let mut disk = disk_with_quarantine(&dir);
        assert!(disk.read(bad).unwrap().chunk().is_none());
        assert!(disk.read(good).unwrap().chunk().is_some());
        assert!(!dir.join("quarantine/r.0.0/attempt-2").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_failed_region_write_leaves_the_retry_to_the_caller() {
        let dir = temp_dir("retry_by_caller");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("r.1.0.mca")).unwrap();
        let mut disk = disk_in(dir.clone());
        let ok = ColumnPos::new(0, 0);
        let failing = ColumnPos::new(32, 0);
        write(&mut disk, ok, versioned(Block::Stone, ChunkStatus::Full)).unwrap();
        assert!(
            write(
                &mut disk,
                failing,
                versioned(Block::Stone, ChunkStatus::Full)
            )
            .is_err()
        );
        assert!(dir.join("r.0.0.mca").is_file());
        assert!(
            disk_in(dir.clone()).read(failing).is_err(),
            "a file that cannot be read is not a missing column"
        );

        std::fs::remove_dir_all(dir.join("r.1.0.mca")).unwrap();
        write(
            &mut disk,
            failing,
            versioned(Block::Dirt, ChunkStatus::Full),
        )
        .unwrap();
        let mut disk = disk_in(dir.clone());
        let read = read_back(&mut disk, failing);
        assert_eq!(
            read.sections[0].blocks.get_cell(0, 0, 0),
            Some(test_corpus().0.default_state_of(Block::Dirt.id()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_reopened_region_keeps_the_sectors_of_a_failed_batch_over_its_file_header() {
        let dir = temp_dir("held_header");
        let _ = std::fs::remove_dir_all(&dir);
        let (failed, later) = (ColumnPos::new(0, 0), ColumnPos::new(1, 0));
        let path = dir.join("r.0.0.mca");
        write(
            &mut disk_in(dir.clone()),
            failed,
            versioned(Block::Stone, ChunkStatus::Full),
        )
        .unwrap();
        let mut disk = disk_in(dir.clone());
        assert!(disk.read(failed).unwrap().chunk().is_some());
        let mut bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(write(&mut disk, failed, versioned(Block::Dirt, ChunkStatus::Full)).is_err());
        std::fs::remove_dir(&path).unwrap();
        bytes[..4].copy_from_slice(&((3u32 << 8) | 1).to_be_bytes());
        std::fs::write(&path, bytes).unwrap();
        let region = RegionPos::new(0, 0);
        for x in 1..=i32::try_from(OPEN_REGIONS).unwrap() {
            if !disk.open.iter().any(|(open_at, _)| *open_at == region) {
                break;
            }
            write(
                &mut disk,
                ColumnPos::new(x * 32, 0),
                versioned(Block::Stone, ChunkStatus::Full),
            )
            .unwrap();
        }
        assert!(!disk.open.iter().any(|(open_at, _)| *open_at == region));

        write(&mut disk, later, versioned(Block::Stone, ChunkStatus::Full)).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let first_sector = |slot: usize| {
            u32::from_be_bytes(bytes[slot * 4..slot * 4 + 4].try_into().unwrap()) >> 8
        };
        assert_eq!([first_sector(0), first_sector(1)], [2, 4]);
        assert_eq!(
            read_back(&mut disk_in(dir.clone()), failed).sections[0]
                .blocks
                .get_cell(0, 0, 0),
            Some(test_corpus().0.default_state_of(Block::Stone.id()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_region_shorter_than_its_header_reads_as_no_record_and_takes_a_write() {
        let dir = temp_dir("short_header");
        let _ = std::fs::remove_dir_all(&dir);
        let pos = ColumnPos::new(0, 0);
        std::fs::create_dir_all(dir.join("region")).unwrap();
        std::fs::write(dir.join("region/r.0.0.mca"), [0u8; 2]).unwrap();
        let mut disk = disk_with_quarantine(&dir);
        assert!(disk.read(pos).unwrap().chunk().is_none());
        assert!(!dir.join("quarantine").exists());

        write(
            &mut disk,
            pos,
            VersionedChunk {
                version: ChunkVersion::default(),
                chunk: column(Block::Dirt, biome(), ChunkStatus::Full),
            },
        )
        .unwrap();
        let read = read_back(&mut disk, pos);
        assert_eq!(
            read.sections[0].blocks.get_cell(0, 0, 0),
            Some(test_corpus().0.default_state_of(Block::Dirt.id()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_flush_copies_a_region_with_a_damaged_slot_before_rewriting_it() {
        let dir = temp_dir("flush_damaged_slot");
        let _ = std::fs::remove_dir_all(&dir);
        let mut disk = disk_with_quarantine(&dir);
        write(
            &mut disk,
            ColumnPos::new(0, 0),
            VersionedChunk {
                version: ChunkVersion::default(),
                chunk: column(Block::Stone, biome(), ChunkStatus::Full),
            },
        )
        .unwrap();
        let region = dir.join("region/r.0.0.mca");
        let mut bytes = std::fs::read(&region).unwrap();
        bytes[4..8].copy_from_slice(&((900u32 << 8) | 1).to_be_bytes());
        std::fs::write(&region, bytes).unwrap();

        let mut disk = disk_with_quarantine(&dir);
        write(
            &mut disk,
            ColumnPos::new(2, 0),
            VersionedChunk {
                version: ChunkVersion::default(),
                chunk: column(Block::Dirt, biome(), ChunkStatus::Full),
            },
        )
        .unwrap();
        assert!(
            dir.join("quarantine/r.0.0/attempt-1/r.0.0.mca").is_file(),
            "the damaged slot must be copied before the rewrite drops it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_region_that_cannot_be_copied_is_not_read_as_missing() {
        let dir = temp_dir("quarantine_failure");
        let _ = std::fs::remove_dir_all(&dir);
        let pos = ColumnPos::new(0, 0);
        let mut disk = disk_with_quarantine(&dir);
        write(
            &mut disk,
            pos,
            VersionedChunk {
                version: ChunkVersion::default(),
                chunk: column(Block::Stone, biome(), ChunkStatus::Full),
            },
        )
        .unwrap();
        let region = dir.join("region/r.0.0.mca");
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&region)
            .unwrap();
        file.set_len(2 * SECTOR_BYTES as u64).unwrap();
        drop(file);
        std::fs::write(dir.join("quarantine"), b"").unwrap();

        let mut disk = disk_with_quarantine(&dir);
        assert!(
            disk.read(pos).is_err(),
            "a failed copy must not look missing"
        );
        assert!(write(&mut disk, pos, versioned(Block::Dirt, ChunkStatus::Full)).is_err());
        assert_eq!(
            std::fs::metadata(&region).unwrap().len(),
            2 * SECTOR_BYTES as u64
        );

        std::fs::remove_file(dir.join("quarantine")).unwrap();
        assert!(
            disk.read(pos).is_err() && !dir.join("quarantine").exists(),
            "a read soon after a failed copy does not copy the region again"
        );
        disk.begin_flush();
        assert!(
            disk.read(pos).unwrap().chunk().is_none(),
            "a flush ends the pause of the copy"
        );
        assert!(dir.join("quarantine/r.0.0/attempt-1/r.0.0.mca").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_damaged_region_with_no_quarantine_directory_is_never_written_over() {
        let cases: [(&str, fn(&mut Vec<u8>)); 2] = [
            ("a slot outside the file", |bytes| {
                bytes.truncate(2 * SECTOR_BYTES);
            }),
            ("a record that does not decode", |bytes| {
                let payload = record_at_slot_zero(bytes) + 5;
                bytes[payload..payload + 16].fill(0xff);
            }),
        ];
        for (name, damage) in cases {
            let dir = temp_dir("no_quarantine");
            let _ = std::fs::remove_dir_all(&dir);
            let pos = ColumnPos::new(0, 0);
            let mut disk = disk_with_quarantine(&dir);
            write(&mut disk, pos, versioned(Block::Stone, ChunkStatus::Full)).unwrap();
            let region = dir.join("region/r.0.0.mca");
            let mut damaged = std::fs::read(&region).unwrap();
            damage(&mut damaged);
            std::fs::write(&region, &damaged).unwrap();

            let mut disk = disk_in(dir.join("region"));
            assert!(disk.read(pos).is_err(), "{name}");
            assert!(
                write(&mut disk, pos, versioned(Block::Dirt, ChunkStatus::Full)).is_err(),
                "{name}"
            );
            assert!(std::fs::read(&region).unwrap() == damaged, "{name}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    fn old_region_handles_are_released() {
        let dir = temp_dir("release");
        let _ = std::fs::remove_dir_all(&dir);
        let mut disk = disk_with_quarantine(&dir);
        for x in 0..=i32::try_from(OPEN_REGIONS).unwrap() {
            write(
                &mut disk,
                ColumnPos::new(x * 32, 0),
                VersionedChunk {
                    version: ChunkVersion::default(),
                    chunk: column(Block::Stone, biome(), ChunkStatus::Full),
                },
            )
            .unwrap();
        }
        for x in 0..=i32::try_from(OPEN_REGIONS).unwrap() {
            assert!(
                disk.read(ColumnPos::new(x * 32, 0))
                    .unwrap()
                    .chunk()
                    .is_some()
            );
            assert!(disk.open_regions() <= OPEN_REGIONS);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_missing_region_is_not_quarantined() {
        let dir = temp_dir("missing");
        let _ = std::fs::remove_dir_all(&dir);
        let mut disk = disk_with_quarantine(&dir);
        assert!(disk.read(ColumnPos::new(0, 0)).unwrap().chunk().is_none());
        assert!(!dir.join("quarantine").exists());
    }

    #[test]
    fn a_region_read_as_absent_finds_a_column_written_to_it_later() {
        let dir = temp_dir("absent_then_written");
        let _ = std::fs::remove_dir_all(&dir);
        let mut disk = disk_with_quarantine(&dir);
        let key = ColumnPos::new(3, 4);
        assert!(disk.read(key).unwrap().chunk().is_none());
        let others =
            (1..=i32::try_from(OPEN_REGIONS).unwrap()).map(|region| ColumnPos::new(32 * region, 0));
        for written in std::iter::once(key).chain(others) {
            write(
                &mut disk,
                written,
                VersionedChunk {
                    version: ChunkVersion::default(),
                    chunk: column(Block::Stone, biome(), ChunkStatus::Full),
                },
            )
            .unwrap();
        }
        assert!(
            disk.read(key).unwrap().chunk().is_some(),
            "a region that the disk created is present after its handle closes"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_region_file_that_appears_after_a_missing_read_keeps_its_columns() {
        let dir = temp_dir("appears_later");
        let _ = std::fs::remove_dir_all(&dir);
        let [read_first, saved, written] = [0, 1, 2].map(|x| ColumnPos::new(x, 0));
        for (name, reads_again) in [("read and write", false), ("two reads", true)] {
            let mut disk = disk_with_quarantine(&dir);
            assert!(disk.read(read_first).unwrap().chunk().is_none(), "{name}");
            write(
                &mut disk_with_quarantine(&dir),
                saved,
                versioned(Block::Dirt, ChunkStatus::Full),
            )
            .unwrap();
            if reads_again {
                assert!(disk.read(saved).unwrap().chunk().is_some(), "{name}");
            }
            write(
                &mut disk,
                written,
                versioned(Block::Stone, ChunkStatus::Full),
            )
            .unwrap();
            for key in [saved, written] {
                assert!(
                    disk_with_quarantine(&dir)
                        .read(key)
                        .unwrap()
                        .chunk()
                        .is_some(),
                    "{name}: the column {key:?} is lost"
                );
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn quarantine_copies_an_external_column_beside_its_region() {
        let dir = temp_dir("quarantine_external");
        let _ = std::fs::remove_dir_all(&dir);
        let region_dir = dir.join("region");
        std::fs::create_dir_all(&region_dir).unwrap();
        let mut region = vec![0u8; 3 * SECTOR_BYTES];
        region[..3].copy_from_slice(&[0, 0, 2]);
        region[3] = 1;
        let stub = 2 * SECTOR_BYTES;
        region[stub..stub + 4].copy_from_slice(&1i32.to_be_bytes());
        region[stub + 4] = 2 | 128;
        std::fs::write(region_dir.join("r.0.0.mca"), region).unwrap();
        std::fs::write(region_dir.join("c.0.0.mcc"), b"not a compressed chunk").unwrap();

        let mut disk = disk_with_quarantine(&dir);
        assert!(disk.read(ColumnPos::new(0, 0)).unwrap().chunk().is_none());
        let attempt = dir.join("quarantine/r.0.0/attempt-1");
        assert!(attempt.join("r.0.0.mca").is_file());
        assert!(attempt.join("c.0.0.mcc").is_file());

        std::fs::remove_file(region_dir.join("c.0.0.mcc")).unwrap();
        let mut disk = disk_with_quarantine(&dir);
        assert!(
            disk.read(ColumnPos::new(0, 0)).unwrap().chunk().is_none(),
            "an absent external file leaves nothing to copy"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn record_at_slot_zero(region: &[u8]) -> usize {
        let entry = u32::from_be_bytes(region[..4].try_into().unwrap());
        (entry >> 8) as usize * SECTOR_BYTES
    }

    fn each_record_compression_writes_its_compression_byte_and_reads_back() {
        let cases = [
            (None, 4),
            (Some(RecordCompression::Zlib), 2),
            (Some(RecordCompression::Uncompressed), 3),
            (Some(RecordCompression::Lz4), 4),
        ];
        for (compression, byte) in cases {
            let dir = temp_dir(&format!("record_compression_{byte}"));
            let _ = std::fs::remove_dir_all(&dir);
            let key = ColumnPos::new(0, 0);
            let mut disk = disk_with_quarantine(&dir);
            if let Some(compression) = compression {
                disk = disk.with_record_compression(compression);
            }
            write(&mut disk, key, versioned(Block::Stone, ChunkStatus::Full)).unwrap();
            drop(disk);
            let region = std::fs::read(dir.join("region/r.0.0.mca")).unwrap();
            assert_eq!(
                region[record_at_slot_zero(&region) + 4],
                byte,
                "{compression:?}"
            );
            let mut disk = disk_with_quarantine(&dir);
            assert!(matches!(disk.read(key).unwrap(), DiskRead::Found(_)));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    fn an_external_column_whose_stub_names_another_method_loads_and_is_written_again() {
        let dir = temp_dir("external_method");
        let _ = std::fs::remove_dir_all(&dir);
        let key = ColumnPos::new(0, 0);
        let mut disk = disk_with_quarantine(&dir);
        write(&mut disk, key, versioned(Block::Stone, ChunkStatus::Full)).unwrap();
        drop(disk);

        let region_path = dir.join("region/r.0.0.mca");
        let mut region = std::fs::read(&region_path).unwrap();
        let record = record_at_slot_zero(&region);
        assert_eq!(region[record + 4], 4, "a fresh disk writes lz4");
        let length = i32::from_be_bytes(region[record..record + 4].try_into().unwrap()) as usize;
        let payload = region[record + 5..record + 4 + length].to_vec();
        std::fs::write(dir.join("region/c.0.0.mcc"), payload).unwrap();
        region[record..record + 4].copy_from_slice(&1i32.to_be_bytes());
        region[record + 4] = 2 | 128;
        std::fs::write(&region_path, region).unwrap();

        let mut disk = disk_with_quarantine(&dir);
        let DiskRead::Recovered(column) = disk.read(key).unwrap() else {
            panic!("the column is recovered");
        };
        assert!(!dir.join("quarantine").exists());
        write(&mut disk, key, column).unwrap();
        drop(disk);

        let region = std::fs::read(&region_path).unwrap();
        assert_eq!(region[record_at_slot_zero(&region) + 4], 4);
        let mut disk = disk_with_quarantine(&dir);
        assert!(matches!(disk.read(key).unwrap(), DiskRead::Found(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn test_biome() -> u8 {
        test_registries()
            .registry::<BiomeFile>()
            .and_then(|registry| registry.iter().next())
            .and_then(|(id, _, _)| id.narrow().ok())
            .expect("the test corpus has a biome")
    }

    fn at_version(version: u64, block: Block) -> VersionedChunk<StoredColumn> {
        VersionedChunk {
            version: ChunkVersion(version),
            chunk: column(block, test_biome(), ChunkStatus::Full),
        }
    }

    fn a_saved_column_fills_each_row_of_its_dimension_and_keeps_each_section_at_its_y() {
        let blocks = test_corpus().0.clone();
        let registries = test_registries().clone();
        let mut block_names = PaletteNames::<VoxelId>::new();
        let mut biome_names = PaletteNames::<u8>::new();
        let mut section_at = |block: Block, y: i8| {
            let column = column(block, test_biome(), ChunkStatus::Full);
            let (mut block_map, mut biome_map) = (FxHashMap::default(), FxHashMap::default());
            intern_blocks(&column, &blocks, &mut block_names, &mut block_map).unwrap();
            intern_biomes(&column, &registries, &mut biome_names, &mut biome_map).unwrap();
            let mut chunk =
                chunk_of(ColumnPos::new(0, 0), &column, &block_map, &biome_map).unwrap();
            let mut section = chunk.sections.remove(0);
            section.y = y;
            section.block_states = Some(PalettedContainer::Homogeneous(VoxelId(
                blocks.default_state_of(block.id()).number(),
            )));
            (section, chunk)
        };
        let (dirt, _) = section_at(Block::Dirt, 2);
        let (stone, mut chunk) = section_at(Block::Stone, 0);
        chunk.sections = vec![dirt, stone];
        let mut maps = ColumnHeightmapSet::new(ColumnLayout::new(0, 3).expect("a column extent"));
        maps.surface.0.set(3, 5, 48);
        chunk.heightmaps = heightmaps_of(&maps);

        for (min_section_y, blocks) in [
            (0, vec![Block::Stone, Block::Air, Block::Dirt]),
            (
                -1,
                vec![
                    Block::Air,
                    Block::Stone,
                    Block::Air,
                    Block::Dirt,
                    Block::Air,
                ],
            ),
        ] {
            let layout =
                ColumnLayout::new(min_section_y, blocks.len() as u32).expect("a column extent");

            let read = stored(chunk.clone(), layout, &test_corpus().0, 0).unwrap();

            let cells: Vec<_> = read
                .sections
                .iter()
                .map(|section| section.blocks.get_cell(0, 0, 0))
                .collect();
            let expected: Vec<_> = blocks
                .iter()
                .map(|block| Some(test_corpus().0.default_state_of(block.id())))
                .collect();
            assert_eq!(
                (
                    read.min_section_y,
                    cells,
                    read.heightmaps.surface.0.get(3, 5)
                ),
                (min_section_y, expected, 48),
                "a column saved with three sections in a dimension of {} sections",
                blocks.len()
            );
        }
    }

    fn an_older_write_after_a_flush_does_not_replace_a_newer_column() {
        let dir = temp_dir("older_after_flush");
        let _ = std::fs::remove_dir_all(&dir);
        let key = ColumnPos::new(0, 0);
        let mut disk = disk_in(dir.clone());
        write(&mut disk, key, at_version(2, Block::Stone)).unwrap();
        write(&mut disk, key, at_version(1, Block::Dirt)).unwrap();

        let read = disk.read(key).unwrap().chunk().unwrap();

        assert_eq!(read.version, ChunkVersion(2));
        assert_eq!(
            read.chunk.sections[0].blocks.get_cell(0, 0, 0),
            Some(test_corpus().0.default_state_of(Block::Stone.id()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_flush_forces_what_the_record_writes_left_unforced() {
        for (sync, forces) in [(SynchronousWrites::Off, 2), (SynchronousWrites::On, 0)] {
            let dir = temp_dir(&format!("forces_{sync:?}"));
            let _ = std::fs::remove_dir_all(&dir);
            let mut disk = disk_in(dir.clone()).with_synchronous_writes(sync);
            for x in [0, 1] {
                write(
                    &mut disk,
                    ColumnPos::new(x, 0),
                    versioned(Block::Stone, ChunkStatus::Full),
                )
                .unwrap();
            }

            let mut forced = 0;
            while let ForceOutcome::Forced = disk.force_next() {
                forced += 1;
            }
            assert_eq!(forced, forces, "{sync:?}");
            assert!(
                matches!(disk.force_next(), ForceOutcome::NothingLeft),
                "{sync:?}"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_damaged_or_foreign_region_is_never_lost_or_read_as_missing() {
        a_damaged_region_is_copied_before_a_new_column_replaces_it();
        a_column_of_another_version_is_quarantined();
        a_column_that_is_not_full_reads_as_missing_and_keeps_its_bytes();
        a_bad_column_does_not_hide_its_neighbour();
        a_region_shorter_than_its_header_reads_as_no_record_and_takes_a_write();
        a_flush_copies_a_region_with_a_damaged_slot_before_rewriting_it();
        a_region_that_cannot_be_copied_is_not_read_as_missing();
        a_damaged_region_with_no_quarantine_directory_is_never_written_over();
        quarantine_copies_an_external_column_beside_its_region();
        old_region_handles_are_released();
        a_missing_region_is_not_quarantined();
    }

    #[test]
    fn failed_stale_and_unforced_writes_keep_the_newest_column() {
        a_failed_region_write_leaves_the_retry_to_the_caller();
        a_reopened_region_keeps_the_sectors_of_a_failed_batch_over_its_file_header();
        an_older_write_after_a_flush_does_not_replace_a_newer_column();
        a_flush_forces_what_the_record_writes_left_unforced();
    }

    #[test]
    fn a_saved_column_keeps_the_region_format_and_reads_back() {
        a_column_written_to_a_region_reads_back_and_keeps_its_neighbour();
        a_default_state_is_written_as_a_bare_id_and_any_other_with_all_its_properties();
        a_full_column_with_world_generation_heightmaps_loads_and_ignores_them();
        a_full_column_without_its_four_heightmaps_does_not_load();
        unknown_block_entities_and_structures_round_trip();
        each_record_compression_writes_its_compression_byte_and_reads_back();
        an_external_column_whose_stub_names_another_method_loads_and_is_written_again();
        a_saved_column_fills_each_row_of_its_dimension_and_keeps_each_section_at_its_y();
    }
}
