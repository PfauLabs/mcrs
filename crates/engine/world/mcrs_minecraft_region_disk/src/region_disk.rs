use crate::ColumnEncoder;
use crate::RegionDiskError;
use crate::column_damage::{ColumnDamage, DamagedColumn, RegionDamage};
use crate::column_decoder::{ColumnDecoder, decode_error};
use crate::quarantine::{self, CopyFailure};
use mcrs_engine_store::{
    BatchRecord, ChunkVersion, DecodeEnd, DiskRead, DiskStore, EncodeEnd, Encoding, ForceOutcome,
    Reading, RecordDecision, RecordSize, VersionedChunk,
};
use std::collections::VecDeque;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bevy_tasks::AsyncComputeTaskPool;
use mcrs_atomic_file::force_directory;
use mcrs_minecraft_anvil::StoredColumn;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_region_file::{
    HeldHeader, RecordCompression, RecordPayload, RecordRead, RegionError, RegionErrorKind,
    RegionFile, RegionRecord, StoredRecord, SynchronousWrites, external_file_name,
};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{ColumnPos, RegionPos};
use rustc_hash::FxHashMap;

const OPEN_REGIONS: usize = 32;

const COPY_RETRY: Duration = Duration::from_secs(60);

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

fn damage_or_access(RegionError { path, kind }: RegionError) -> RegionDiskError {
    decode_error(RegionError {
        path,
        kind: kind.widen(),
    })
}

pub struct RegionDisk {
    dir: PathBuf,
    layout: ColumnLayout,
    blocks: Blocks,
    registries: Registries,
    open: VecDeque<(RegionPos, RegionFile)>,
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
            open: VecDeque::new(),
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

    fn decoder(&self) -> ColumnDecoder {
        ColumnDecoder {
            layout: self.layout,
            blocks: self.blocks.clone(),
            registries: self.registries.clone(),
        }
    }

    fn stored_record(&mut self, key: ColumnPos) -> Result<Option<StoredRecord>, RegionDiskError> {
        let at = RegionPos::from(key);
        if let Some(ColumnFate::Quarantined | ColumnFate::BelowFull) = self.fates.get(&key) {
            return Ok(None);
        }
        let Some(region) = self.take_region(at)? else {
            return Ok(None);
        };
        match region.stored_record(key).map_err(damage_or_access) {
            Ok(record) => {
                self.keep_open(at, region);
                Ok(record)
            }
            Err(RegionDiskError::Damage(damage)) => {
                self.quarantine(key, region, damage)?;
                Ok(None)
            }
            Err(error) => {
                self.release(at, region);
                Err(error)
            }
        }
    }

    pub fn read_column(
        &mut self,
        key: ColumnPos,
    ) -> Result<DiskRead<StoredColumn>, RegionDiskError> {
        let Some(record) = self.stored_record(key)? else {
            return Ok(DiskRead::Missing);
        };
        let decoded = self.decoder().decode(key, &record);
        self.finish_read(key, decoded)
    }

    fn path(&self, region: RegionPos) -> PathBuf {
        self.dir.join(format!("r.{}.{}.mca", region.x, region.z))
    }
}

impl DiskStore for RegionDisk {
    type Key = ColumnPos;
    type Chunk = StoredColumn;
    type Encoded = RecordPayload;
    type Decoded = Result<Option<RecordRead<Option<StoredColumn>>>, RegionDiskError>;
    type Error = RegionDiskError;
    type Region = RegionPos;

    fn region_of(key: ColumnPos) -> RegionPos {
        RegionPos::from(key)
    }

    fn read(
        &mut self,
        key: ColumnPos,
        begin: impl FnOnce() -> DecodeEnd<Self>,
    ) -> Reading<StoredColumn, RegionDiskError> {
        let Some(pool) = AsyncComputeTaskPool::try_get() else {
            return Reading::Done(self.read_column(key));
        };
        let record = match self.stored_record(key) {
            Ok(Some(record)) => record,
            Ok(None) => return Reading::Done(Ok(DiskRead::Missing)),
            Err(error) => return Reading::Done(Err(error)),
        };
        let decoder = self.decoder();
        let end = begin();
        pool.spawn(async move { end.finish(decoder.decode(key, &record)) })
            .detach();
        Reading::Started
    }

    fn finish_read(
        &mut self,
        key: ColumnPos,
        decoded: Self::Decoded,
    ) -> Result<DiskRead<StoredColumn>, RegionDiskError> {
        let read = match decoded {
            Ok(read) => read,
            Err(RegionDiskError::Damage(damage)) => {
                match self.take_region(RegionPos::from(key)) {
                    Ok(Some(region)) => self.quarantine(key, region, damage)?,
                    Ok(None) => {}
                    Err(error) => {
                        self.fates.insert(key, ColumnFate::Damaged);
                        return Err(error.into());
                    }
                }
                return Ok(DiskRead::Missing);
            }
            Err(error) => return Err(error),
        };
        let Some(read) = read else {
            return Ok(DiskRead::Missing);
        };
        let Some(chunk) = read.value else {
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
            "an external column file has another compression than its stub, the column loads with the compression of its bytes"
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
        begin: impl FnOnce() -> EncodeEnd<Self>,
    ) -> Encoding<RecordPayload, RegionDiskError> {
        let encoder = self.encoder();
        let Some(pool) = AsyncComputeTaskPool::try_get() else {
            return Encoding::Done(encoder.encode(key, column));
        };
        let column = column.clone();
        let end = begin();
        pool.spawn(async move { end.finish(encoder.encode(key, &column)) })
            .detach();
        Encoding::Started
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
    fn quarantine(
        &mut self,
        key: ColumnPos,
        region: RegionFile,
        damage: ColumnDamage,
    ) -> Result<(), RegionDiskError> {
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
                Ok(())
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
            let decoded = match region.stored_record(column) {
                Ok(Some(record)) => self.decoder().decode(column, &record),
                Ok(None) => continue,
                Err(error) => Err(damage_or_access(error)),
            };
            match decoded {
                Ok(_) => {}
                Err(RegionDiskError::Damage(found)) => damage.push(DamagedColumn {
                    column,
                    damage: found,
                }),
                Err(error) => return Err(error),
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
        let Some(root) = self.quarantine.as_deref() else {
            return Err(RegionDiskError::NoQuarantine { region: at, damage });
        };
        match self.copies.get(&at) {
            Some(QuarantineCopy::Made) => return Ok(damage),
            Some(&QuarantineCopy::Failed {
                at: failed_at,
                cause,
            }) if failed_at.elapsed() < COPY_RETRY => {
                return Err(RegionDiskError::CopyPaused { region: at, cause });
            }
            _ => {}
        }
        match quarantine::quarantine_region(root, region, &damage).map_err(CopyFailure::from) {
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
        if self.open.len() >= OPEN_REGIONS
            && let Some((oldest, closed)) = self.open.pop_front()
        {
            self.release(oldest, closed);
        }
        self.open.push_back((at, region));
    }

    fn release(&mut self, at: RegionPos, region: RegionFile) {
        if region.has_failed_records() {
            self.held.insert(at, HeldHeader::from(region));
        }
    }

    fn take_region(&mut self, at: RegionPos) -> Result<Option<RegionFile>, RegionError> {
        let index = self.open.iter().position(|(open_at, _)| *open_at == at);
        if let Some((_, region)) = index.and_then(|index| self.open.remove(index)) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column_decoder::stored;
    use crate::column_encoder::{chunk_of, heightmaps_of, intern_biomes, intern_blocks};
    use mcrs_engine_store::{ChunkVersion, DiskStore};
    use mcrs_minecraft_anvil::{Chunk, PaletteNames, StoredSection, StoredTick};
    use mcrs_minecraft_biome_file::BiomeFile;
    use mcrs_minecraft_block_entity::{JigsawFront, SavedBlockEntity, TypedBlockEntity};
    use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
    use mcrs_minecraft_block_key::block_keys::Block;
    use mcrs_minecraft_block_key::fluid_keys::Fluid;
    use mcrs_minecraft_chunk::{
        BlockLight, ChunkBlocks, ColumnHeights, LightStorage, PalettedContainer, SkyLight, VoxelId,
        VoxelPalette,
    };
    use mcrs_minecraft_heightmap::ColumnHeightmapSet;
    use mcrs_minecraft_region_file::SECTOR_BYTES;
    use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
    use mcrs_voxel::{BlockPos, LocalPos};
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
        disk.read_column(key).unwrap().chunk().unwrap().chunk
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
        assert!(
            disk.read_column(ColumnPos::new(0, 0))
                .unwrap()
                .chunk()
                .is_none()
        );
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
        chunk.block_entities.push(SavedBlockEntity::Kept(raw));
        let spawner =
            TypedBlockEntity::mob_spawner(BlockPos::new(7, 8, 9), "minecraft:cave_spider");
        let spawner = SavedBlockEntity::from_typed(spawner).unwrap();
        chunk.block_entities.push(
            SavedBlockEntity::read_placed(
                spawner.saved().clone(),
                BlockEntityType::MobSpawner,
                BlockPos::new(7, 8, 9),
                JigsawFront::default(),
            )
            .entity,
        );
        place(&mut chunk, Block::Spawner, [7, 8, 9]);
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
        let expected: Vec<_> = written
            .block_entities
            .iter()
            .map(as_the_writer_has_it)
            .collect();
        assert_eq!(compounds(&read.block_entities), compounds(&expected));
        assert_eq!(read.structures, written.structures);
        assert_eq!(read.post_processing, written.post_processing);
        assert_eq!(read.upgrade_data.sides, written.upgrade_data.sides);
        assert_eq!(read.blending_data, written.blending_data);
        assert_eq!(read.ticks, written.ticks);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_block_entity_that_does_not_decode_is_written_again_as_it_was_saved() {
        use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};

        let mut raw = NbtCompound::new();
        raw.put_string("id", "minecraft:mob_spawner".to_owned());
        raw.put_int("x", 1);
        raw.put_int("y", 2);
        raw.put_int("z", 3);
        raw.put_int("SpawnData", 1);
        let mut chest = NbtCompound::new();
        chest.put_string("id", "minecraft:chest".to_owned());
        chest.put_int("x", 2);
        chest.put_int("y", 2);
        chest.put_int("z", 3);
        chest.put_string("LootTable", "minecraft:chests/simple_dungeon".to_owned());
        let mut stack = NbtCompound::new();
        stack.put_string("id", "minecraft:bread".to_owned());
        chest.put_list("Items", vec![NbtTag::Compound(stack)]);
        let mut nameless = NbtCompound::new();
        nameless.put_int("id", 7);
        nameless.put_string("x", "east".to_owned());
        let placed = |compound, kind, at| {
            SavedBlockEntity::read_placed(compound, kind, at, JigsawFront::default()).entity
        };
        let entries = [
            placed(raw, BlockEntityType::MobSpawner, BlockPos::new(1, 2, 3)),
            placed(chest, BlockEntityType::Chest, BlockPos::new(2, 2, 3)),
            SavedBlockEntity::Kept(nameless),
        ];
        let mut chunk = column(Block::Stone, biome(), ChunkStatus::Full);
        chunk.block_entities.extend(entries.clone());
        place(&mut chunk, Block::Spawner, [1, 2, 3]);
        place(&mut chunk, Block::Chest, [2, 2, 3]);

        for save in ["undecodable_first", "undecodable_again"] {
            let dir = temp_dir(save);
            let _ = std::fs::remove_dir_all(&dir);
            write(
                &mut disk_in(dir.clone()),
                ColumnPos::new(0, 0),
                VersionedChunk {
                    version: ChunkVersion::default(),
                    chunk,
                },
            )
            .unwrap();
            chunk = read_back(&mut disk_in(dir.clone()), ColumnPos::new(0, 0));
            let expected: Vec<_> = entries.iter().map(as_the_writer_has_it).collect();
            assert_eq!(chunk.block_entities, expected);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_column_loads_each_block_entity_by_its_position_and_the_block_there() {
        let entry = |kind: Option<BlockEntityType>, [x, y, z]: [i32; 3], table: &str| {
            let mut compound = mcrs_minecraft_nbt::nbt_tag::NbtCompound::new();
            compound.put_int("x", x);
            compound.put_int("y", y);
            compound.put_int("z", z);
            compound.put_string("LootTable", table.to_owned());
            match kind {
                Some(kind) => {
                    let at = BlockPos::new(x, y, z);
                    SavedBlockEntity::read_placed(compound, kind, at, JigsawFront::default()).entity
                }
                None => SavedBlockEntity::Kept(compound),
            }
        };
        let chest = |at, table| entry(Some(BlockEntityType::Chest), at, table);
        let furnace = |at| entry(Some(BlockEntityType::Furnace), at, "test:furnace");
        let nameless = |at| entry(None, at, "test:nameless");

        let mut chunk = column(Block::Stone, biome(), ChunkStatus::Full);
        for x in 1..6 {
            place(&mut chunk, Block::Chest, [x, 2, 3]);
        }
        chunk.block_entities = vec![
            chest([17, 2, 3], "test:wrapped"),
            chest([2, 2, 3], "test:earlier"),
            chest([2, 2, 3], "test:later"),
            furnace([3, 2, 3]),
            chest([3, 2, 3], "test:beside_a_kept_entry"),
            chest([4, 2, 3], "test:beside_a_kept_entry"),
            nameless([4, 2, 3]),
            furnace([5, 2, 3]),
            furnace([5, 2, 3]),
            chest([6, 2, 3], "test:on_stone"),
            chest([1, 40, 3], "test:outside"),
        ];
        let loaded = vec![
            chest([1, 2, 3], "test:wrapped"),
            chest([2, 2, 3], "test:later"),
            furnace([3, 2, 3]),
            chest([3, 2, 3], "test:beside_a_kept_entry"),
            chest([4, 2, 3], "test:beside_a_kept_entry"),
            nameless([4, 2, 3]),
            furnace([5, 2, 3]),
            furnace([5, 2, 3]),
            chest([6, 2, 3], "test:on_stone"),
            chest([1, 40, 3], "test:outside"),
        ];
        let kinds = |entries: &[SavedBlockEntity]| {
            entries
                .iter()
                .map(SavedBlockEntity::is_opaque)
                .collect::<Vec<_>>()
        };

        let dir = temp_dir("block_entities_by_position");
        let _ = std::fs::remove_dir_all(&dir);
        write(
            &mut disk_in(dir.clone()),
            ColumnPos::new(0, 0),
            VersionedChunk {
                version: ChunkVersion::default(),
                chunk,
            },
        )
        .unwrap();
        let read = read_back(&mut disk_in(dir.clone()), ColumnPos::new(0, 0));
        let expected: Vec<_> = loaded.iter().map(as_the_writer_has_it).collect();
        assert_eq!(compounds(&read.block_entities), compounds(&expected));
        assert_eq!(
            kinds(&read.block_entities),
            [
                false, false, true, false, false, true, true, true, true, true
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn compounds(entries: &[SavedBlockEntity]) -> Vec<mcrs_minecraft_nbt::nbt_tag::NbtCompound> {
        entries
            .iter()
            .map(|entity| entity.saved().clone())
            .collect()
    }

    fn as_the_writer_has_it(entity: &SavedBlockEntity) -> SavedBlockEntity {
        let Some(entry) = entity.modelled() else {
            return entity.clone();
        };
        let mut compound = entity.saved().clone();
        compound.put_byte("keepPacked", 0);
        let at = entry.position().expect("a placed block entity");
        SavedBlockEntity::read_placed(compound, entry.kind(), at, JigsawFront::default()).entity
    }

    fn place(column: &mut StoredColumn, block: Block, [x, y, z]: [usize; 3]) {
        let state = test_corpus().0.default_state_of(block.id());
        column.sections[0]
            .blocks
            .make_mut()
            .set_cell(x, y, z, state);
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
        assert!(disk.read_column(pos).unwrap().chunk().is_none());
        let attempt = dir.join("quarantine/r.0.0/attempt-1");
        assert!(attempt.join("r.0.0.mca").is_file());
        assert!(attempt.join("report.txt").is_file());
        assert!(disk.read_column(pos).unwrap().chunk().is_none());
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
        assert!(disk.read_column(pos).unwrap().chunk().is_none());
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
        assert!(disk.read_column(pos).unwrap().chunk().is_none());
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
        assert!(disk.read_column(bad).unwrap().chunk().is_none());
        assert!(disk.read_column(good).unwrap().chunk().is_some());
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
            disk_in(dir.clone()).read_column(failing).is_err(),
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
        assert!(disk.read_column(failed).unwrap().chunk().is_some());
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
        assert!(disk.read_column(pos).unwrap().chunk().is_none());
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
            disk.read_column(pos).is_err(),
            "a failed copy must not look missing"
        );
        assert!(write(&mut disk, pos, versioned(Block::Dirt, ChunkStatus::Full)).is_err());
        assert_eq!(
            std::fs::metadata(&region).unwrap().len(),
            2 * SECTOR_BYTES as u64
        );

        std::fs::remove_file(dir.join("quarantine")).unwrap();
        assert!(
            disk.read_column(pos).is_err() && !dir.join("quarantine").exists(),
            "a read soon after a failed copy does not copy the region again"
        );
        disk.begin_flush();
        assert!(
            disk.read_column(pos).unwrap().chunk().is_none(),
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
            assert!(disk.read_column(pos).is_err(), "{name}");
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
                disk.read_column(ColumnPos::new(x * 32, 0))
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
        assert!(
            disk.read_column(ColumnPos::new(0, 0))
                .unwrap()
                .chunk()
                .is_none()
        );
        assert!(!dir.join("quarantine").exists());
    }

    #[test]
    fn a_region_read_as_absent_finds_a_column_written_to_it_later() {
        let dir = temp_dir("absent_then_written");
        let _ = std::fs::remove_dir_all(&dir);
        let mut disk = disk_with_quarantine(&dir);
        let key = ColumnPos::new(3, 4);
        assert!(disk.read_column(key).unwrap().chunk().is_none());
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
            disk.read_column(key).unwrap().chunk().is_some(),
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
            assert!(
                disk.read_column(read_first).unwrap().chunk().is_none(),
                "{name}"
            );
            write(
                &mut disk_with_quarantine(&dir),
                saved,
                versioned(Block::Dirt, ChunkStatus::Full),
            )
            .unwrap();
            if reads_again {
                assert!(disk.read_column(saved).unwrap().chunk().is_some(), "{name}");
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
                        .read_column(key)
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
        assert!(
            disk.read_column(ColumnPos::new(0, 0))
                .unwrap()
                .chunk()
                .is_none()
        );
        let attempt = dir.join("quarantine/r.0.0/attempt-1");
        assert!(attempt.join("r.0.0.mca").is_file());
        assert!(attempt.join("c.0.0.mcc").is_file());

        std::fs::remove_file(region_dir.join("c.0.0.mcc")).unwrap();
        let mut disk = disk_with_quarantine(&dir);
        assert!(
            disk.read_column(ColumnPos::new(0, 0))
                .unwrap()
                .chunk()
                .is_none(),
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
            assert!(matches!(disk.read_column(key).unwrap(), DiskRead::Found(_)));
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
        let DiskRead::Recovered(column) = disk.read_column(key).unwrap() else {
            panic!("the column is recovered");
        };
        assert!(!dir.join("quarantine").exists());
        write(&mut disk, key, column).unwrap();
        drop(disk);

        let region = std::fs::read(&region_path).unwrap();
        assert_eq!(region[record_at_slot_zero(&region) + 4], 4);
        let mut disk = disk_with_quarantine(&dir);
        assert!(matches!(disk.read_column(key).unwrap(), DiskRead::Found(_)));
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

        let read = disk.read_column(key).unwrap().chunk().unwrap();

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
