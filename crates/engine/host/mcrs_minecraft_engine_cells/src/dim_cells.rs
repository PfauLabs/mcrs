use std::collections::BTreeMap;
use std::collections::hash_map::Entry;
use std::mem;
use std::pin::pin;

use bevy_app::{App, Last, MainScheduleOrder, Plugin, SubApp};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::World;
use bevy_platform::cell::SyncCell;
use bevy_tasks::AsyncComputeTaskPool;
use bevy_tasks::block_on;
use bevy_tasks::futures::check_ready;
use mcrs_engine_cell::{CellId, Cells, Tick};
use mcrs_engine_link::Placement;
use mcrs_engine_store::{
    BatchRecord, ChunkVersion, DecodeEnd, DiskRead, DiskStore, EncodeEnd, Encoding, ForceOutcome,
    MemoryDisk, Reading, RecordDecision, RecordSize, VersionedChunk,
};
use mcrs_engine_store::{SharedStore, StoreInput, StoreOutput};
use mcrs_minecraft_anvil::StoredColumn;
use mcrs_minecraft_core::{Versioned, WorldDifficulty};
use mcrs_minecraft_engine_column_lifecycle::ColumnCoverage;
use mcrs_minecraft_engine_registries::RegistrySnapshot;
use mcrs_minecraft_environment::{AdvanceTime, WorldClocks};
use mcrs_minecraft_region_disk::{DecodedColumn, RegionDisk, RegionDiskError};
use mcrs_voxel::{ColumnPos, RegionPos};
use rustc_hash::FxHashMap;

use crate::autosave::AutosaveCadence;
use crate::dim_tick;
use crate::dim_tick::{DimInput, DimOutput, DimWorld, TickDimensions, TickDimensionsSet};
use crate::dimension_stats::{DimensionStats, Measure};
use crate::entity_id_ranges::EntityIdRanges;
use crate::roster::PlayerRoster;
use mcrs_minecraft_engine_access::{BanList, Whitelist};
use mcrs_minecraft_engine_bus::{GameTime, PlayerView, WallClock};
use mcrs_minecraft_engine_channel::{
    DimClosed, DimDelivered, DimOpened, JoinPrepared, RosterRow, RoutedInput,
};
use mcrs_minecraft_engine_columns::{
    ColumnStoreInput, ColumnStoreOutput, GenerationAnswer, GenerationAsk, GenerationOutcome,
    SaveRequest, WantKind,
};
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_dimension::{EntityIdRange, GameRules};
use mcrs_minecraft_engine_player_flow::PlayerPersistencePlugin;
use mcrs_minecraft_engine_shared::{OpList, WallClockStart, Weather};
use mcrs_minecraft_engine_tick::{BirthClock, GamePause, TickPace, TickState, TickTiming};
use mcrs_minecraft_profile_key::ServicesKeys;

pub struct DimCellsPlugin;

impl Plugin for DimCellsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PlayerPersistencePlugin);
        app.init_resource::<DimCells>();
        app.init_resource::<EntityIdRanges>();
        app.init_resource::<PlayerRoster>();
        app.init_resource::<RunningDimensions>();
        app.init_resource::<WallClockStart>();
        app.add_message::<DimOpened>();
        app.add_message::<DimClosed>();
        app.add_message::<JoinPrepared>();
        app.add_message::<DimDelivered>();
        app.add_message::<RoutedInput>();
        if let Some(mut order) = app.world_mut().get_resource_mut::<MainScheduleOrder>() {
            order.insert_after(Last, TickDimensions);
        }
        app.configure_sets(
            TickDimensions,
            (TickDimensionsSet::Route, TickDimensionsSet::Tick).chain(),
        );
        app.add_systems(
            TickDimensions,
            tick_dimensions.in_set(TickDimensionsSet::Tick),
        );
    }
}

#[derive(Resource)]
pub struct DimCells {
    worlds: SyncCell<Worlds>,
    dims: BTreeMap<Entity, Dim>,
    retiring: BTreeMap<Entity, Retiring>,
    closing: Vec<ClosingStore>,
    cells: BTreeMap<CellId, Cell>,
    tick: Tick,
    outputs: Vec<DimTicked>,
    wants: FxHashMap<(CellId, ColumnPos), GenerationAsk>,
    routed: Vec<GenerationAsk>,
    save: SavePhase,
    save_failed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SavePhase {
    Idle,
    Requested,
    Complete,
    LastRequested,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportedView {
    pub label: Entity,
    pub view: PlayerView,
}

struct ClosingStore {
    label: Entity,
    store: SharedStore<ColumnDisk, CellId>,
    pending: Option<PendingDisk>,
}

impl ClosingStore {
    fn install_pending(&mut self) {
        if let Some(pending) = self.pending.take() {
            self.store = pending.into_store();
            self.store.request_flush();
        }
    }
}

impl PendingDisk {
    fn into_store(self) -> SharedStore<ColumnDisk, CellId> {
        let mut store = SharedStore::new(self.disk, Placement::Thread);
        for HeldInput { from, input } in self.held {
            store.send(from, input);
        }
        store
    }
}

struct Retiring {
    dim: Dim,
    stage: RetireStage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RetireStage {
    Leaving,
    Saving,
    Saved,
}

pub(crate) struct Retired {
    pub(crate) label: Entity,
    pub(crate) cells: Vec<CellId>,
}

struct Dim {
    cells: Vec<CellId>,
    store: SharedStore<ColumnDisk, CellId>,
    pending: Option<PendingDisk>,
}

struct PendingDisk {
    disk: ColumnDisk,
    held: Vec<HeldInput>,
}

struct HeldInput {
    from: CellId,
    input: ColumnStoreInput,
}

pub(crate) enum ColumnDisk {
    Memory(MemoryDisk<ColumnPos, StoredColumn, RegionDiskError>),
    Region(Box<RegionDisk>),
}

pub(crate) enum ColumnRecord {
    Memory(Box<StoredColumn>),
    Region(<RegionDisk as DiskStore>::Encoded),
}

impl DiskStore for ColumnDisk {
    type Key = ColumnPos;
    type Chunk = StoredColumn;
    type Encoded = ColumnRecord;
    type Decoded = DecodedColumn;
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
        match self {
            Self::Memory(disk) => Reading::Done(Ok(disk.read_chunk(key))),
            Self::Region(disk) => {
                let Some(pool) = AsyncComputeTaskPool::try_get() else {
                    return Reading::Done(disk.read_column(key));
                };
                let record = match disk.stored_record(key) {
                    Ok(Some(record)) => record,
                    Ok(None) => return Reading::Done(Ok(DiskRead::Missing)),
                    Err(error) => return Reading::Done(Err(error)),
                };
                let decoder = disk.decoder();
                let end = begin();
                pool.spawn(async move { end.finish(decoder.decode(key, &record)) })
                    .detach();
                Reading::Started
            }
        }
    }

    fn finish_read(
        &mut self,
        key: ColumnPos,
        decoded: DecodedColumn,
    ) -> Result<DiskRead<StoredColumn>, RegionDiskError> {
        match self {
            Self::Memory(_) => Err(RegionDiskError::OtherDisk),
            Self::Region(disk) => disk.finish_read(key, decoded),
        }
    }

    fn record_decision(
        &self,
        key: ColumnPos,
        chunk: &VersionedChunk<StoredColumn>,
    ) -> RecordDecision {
        match self {
            Self::Memory(disk) => disk.record_decision(key, chunk),
            Self::Region(disk) => disk.record_decision(key, chunk),
        }
    }

    fn encode(
        &mut self,
        key: ColumnPos,
        chunk: &StoredColumn,
        begin: impl FnOnce() -> EncodeEnd<Self>,
    ) -> Encoding<ColumnRecord, RegionDiskError> {
        match self {
            Self::Memory(_) => Encoding::Done(Ok(ColumnRecord::Memory(Box::new(chunk.clone())))),
            Self::Region(disk) => {
                let encoder = disk.encoder();
                let Some(pool) = AsyncComputeTaskPool::try_get() else {
                    return Encoding::Done(encoder.encode(key, chunk).map(ColumnRecord::Region));
                };
                let chunk = chunk.clone();
                let end = begin();
                pool.spawn(async move {
                    end.finish(encoder.encode(key, &chunk).map(ColumnRecord::Region));
                })
                .detach();
                Encoding::Started
            }
        }
    }

    fn record_size(&self, encoded: &ColumnRecord) -> RecordSize {
        match (self, encoded) {
            (Self::Memory(disk), ColumnRecord::Memory(chunk)) => disk.record_size(chunk),
            (Self::Region(disk), ColumnRecord::Region(payload)) => disk.record_size(payload),
            (Self::Memory(_), ColumnRecord::Region(_))
            | (Self::Region(_), ColumnRecord::Memory(_)) => RecordSize::Alone,
        }
    }

    fn write_batch<'a>(
        &mut self,
        records: impl IntoIterator<Item = BatchRecord<'a, ColumnPos, ColumnRecord>, IntoIter: Clone>,
    ) -> Result<(), RegionDiskError> {
        let records = records.into_iter();
        let total = records.clone().count();
        match self {
            Self::Memory(disk) => {
                let memory = records.filter_map(|record| match record.encoded {
                    ColumnRecord::Memory(chunk) => Some(BatchRecord {
                        key: record.key,
                        version: record.version,
                        encoded: &**chunk,
                    }),
                    ColumnRecord::Region(_) => None,
                });
                if memory.clone().count() != total {
                    return Err(RegionDiskError::OtherDisk);
                }
                disk.write_batch(memory)
            }
            Self::Region(disk) => {
                let region = records.filter_map(|record| match record.encoded {
                    ColumnRecord::Region(payload) => Some(BatchRecord {
                        key: record.key,
                        version: record.version,
                        encoded: payload,
                    }),
                    ColumnRecord::Memory(_) => None,
                });
                if region.clone().count() != total {
                    return Err(RegionDiskError::OtherDisk);
                }
                disk.write_batch(region)
            }
        }
    }

    fn begin_flush(&mut self) {
        match self {
            Self::Memory(disk) => disk.begin_flush(),
            Self::Region(disk) => disk.begin_flush(),
        }
    }

    fn force_next(&mut self) -> ForceOutcome<RegionDiskError> {
        match self {
            Self::Memory(disk) => disk.force_next(),
            Self::Region(disk) => disk.force_next(),
        }
    }
}

struct Cell {
    label: Entity,
    store_answers: Vec<ColumnStoreOutput>,
    generated: Vec<GenerationAnswer>,
}

impl Default for DimCells {
    fn default() -> Self {
        Self {
            worlds: SyncCell::new(Worlds::default()),
            dims: BTreeMap::new(),
            retiring: BTreeMap::new(),
            closing: Vec::new(),
            cells: BTreeMap::new(),
            tick: Tick::default(),
            outputs: Vec::new(),
            wants: FxHashMap::default(),
            routed: Vec::new(),
            save: SavePhase::Idle,
            save_failed: false,
        }
    }
}

impl Dim {
    fn new() -> Self {
        Self {
            cells: Vec::new(),
            store: SharedStore::new(ColumnDisk::Memory(MemoryDisk::new()), Placement::Thread),
            pending: None,
        }
    }

    fn send(&mut self, from: CellId, input: ColumnStoreInput) {
        match &mut self.pending {
            Some(pending) => pending.held.push(HeldInput { from, input }),
            None => self.store.send(from, input),
        }
    }

    fn install_pending(&mut self) {
        if let Some(pending) = self.pending.take() {
            self.store = pending.into_store();
        }
    }

    fn owner(&self) -> Option<CellId> {
        self.cells.first().copied()
    }
}

#[derive(Default)]
struct Worlds {
    cells: Cells<DimWorld>,
    #[cfg(feature = "world-access")]
    lent: BTreeMap<CellId, mcrs_engine_cell::Lent<DimWorld>>,
}

pub(crate) struct DimTicked {
    pub(crate) label: Entity,
    pub(crate) cell: CellId,
    pub(crate) output: DimOutput,
}

impl DimCells {
    pub(crate) fn add(&mut self, label: Entity, sub_app: SubApp, placement: Placement) -> CellId {
        let cell = self
            .worlds
            .get()
            .cells
            .add(dim_tick::dim_world(sub_app), placement);
        self.cells.insert(
            cell,
            Cell {
                label,
                store_answers: Vec::new(),
                generated: Vec::new(),
            },
        );
        self.dims
            .entry(label)
            .or_insert_with(Dim::new)
            .cells
            .push(cell);
        cell
    }

    pub(crate) fn set_disk(&mut self, label: Entity, disk: ColumnDisk) {
        if let Some(dim) = self.dims.get_mut(&label) {
            dim.pending = Some(PendingDisk {
                disk,
                held: Vec::new(),
            });
        }
    }

    pub(crate) fn remove(&mut self, label: Entity) -> bool {
        let Some(dim) = self.dims.remove(&label) else {
            return false;
        };
        self.retiring.insert(
            label,
            Retiring {
                dim,
                stage: RetireStage::Leaving,
            },
        );
        true
    }

    pub(crate) fn retire_saved(&mut self) -> Vec<Retired> {
        let mut retired = Vec::new();
        let saved = self
            .retiring
            .extract_if(.., |_, retiring| retiring.stage == RetireStage::Saved);
        let worlds = self.worlds.get();
        for (label, retiring) in saved {
            let Dim {
                cells,
                mut store,
                pending,
                ..
            } = retiring.dim;
            for &cell in &cells {
                self.cells.remove(&cell);
                self.wants.retain(|&(held, _), _| held != cell);
                #[cfg(feature = "world-access")]
                worlds.lent.remove(&cell);
                block_on(worlds.cells.remove(cell));
            }
            store.request_flush();
            self.closing.push(ClosingStore {
                label,
                store,
                pending,
            });
            retired.push(Retired { label, cells });
        }
        retired
    }

    fn settle_closing(&mut self) {
        let mut earlier_waits = false;
        self.closing.retain_mut(|closing| {
            if !earlier_waits {
                closing.install_pending();
            }
            let waits = closing.pending.is_some()
                || match check_ready(&mut pin!(closing.store.flushed())) {
                    None => true,
                    Some(written) => {
                        if !written {
                            tracing::error!(
                                label = ?closing.label,
                                "the columns of a closed dimension were not all written"
                            );
                        }
                        false
                    }
                };
            earlier_waits |= waits;
            waits
        });
        if self.closing.is_empty() && self.retiring.is_empty() {
            for dim in self.dims.values_mut() {
                dim.install_pending();
            }
        }
    }

    #[cfg(feature = "world-access")]
    #[must_use]
    pub fn len(&self) -> usize {
        self.dims.len()
    }

    #[cfg(feature = "world-access")]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.dims.is_empty()
    }

    #[must_use]
    pub fn contains(&self, label: Entity) -> bool {
        self.dims.contains_key(&label)
    }

    #[cfg(feature = "world-access")]
    pub fn labels(&self) -> impl Iterator<Item = Entity> + '_ {
        self.dims.keys().copied()
    }

    #[cfg(feature = "world-access")]
    pub fn cell_sub_apps_mut(&mut self, label: Entity) -> impl Iterator<Item = &mut SubApp> {
        let cells: Vec<CellId> = self.cells_of(label).collect();
        let worlds = self.worlds.get();
        for &cell in &cells {
            lend(worlds, cell);
        }
        worlds
            .lent
            .iter_mut()
            .filter(move |(cell, _)| cells.contains(cell))
            .map(|(_, lent)| lent.world_mut().sub_app_mut())
    }

    #[cfg(feature = "world-access")]
    pub fn sub_apps_mut(&mut self) -> impl Iterator<Item = &mut SubApp> {
        let worlds = self.worlds.get();
        for &cell in self.cells.keys() {
            lend(worlds, cell);
        }
        worlds
            .lent
            .values_mut()
            .map(|lent| lent.world_mut().sub_app_mut())
    }

    #[cfg(feature = "world-access")]
    pub async fn stores_answered(&mut self) {
        for dim in self.dims.values_mut() {
            dim.store.answered().await;
        }
    }

    pub fn request_save_all(&mut self) {
        self.save = SavePhase::Requested;
        self.save_failed = false;
    }

    pub fn request_last_save(&mut self) {
        self.save = SavePhase::LastRequested;
    }

    #[must_use]
    pub fn save_complete(&self) -> bool {
        matches!(
            self.save,
            SavePhase::Idle | SavePhase::Complete | SavePhase::Closed
        ) && self.retiring.is_empty()
            && self.closing.is_empty()
    }

    #[must_use]
    pub fn save_failed(&self) -> bool {
        self.save_failed
    }

    pub fn take_generation_asks(
        &mut self,
        label: Entity,
    ) -> impl Iterator<Item = GenerationAsk> + '_ {
        let routed = self.routed.extract_if(.., move |ask| ask.label == label);
        let raised = self
            .outputs
            .iter_mut()
            .filter(move |ticked| ticked.label == label)
            .flat_map(move |ticked| {
                let cell = ticked.cell;
                ticked
                    .output
                    .generation_asks
                    .drain(..)
                    .map(move |want| GenerationAsk {
                        label,
                        cell,
                        column: want.column,
                        pin: want.pin,
                        kind: want.kind,
                    })
            });
        routed.chain(raised)
    }

    pub fn take_load_centres(
        &mut self,
        label: Entity,
    ) -> impl Iterator<Item = (CellId, Vec<ColumnPos>)> + '_ {
        self.outputs
            .iter_mut()
            .filter(move |ticked| ticked.label == label)
            .filter_map(|ticked| Some((ticked.cell, ticked.output.load_centres.take()?)))
    }

    pub fn take_coverage(&mut self, label: Entity) -> impl Iterator<Item = ColumnCoverage> + '_ {
        self.outputs
            .iter_mut()
            .filter(move |ticked| ticked.label == label)
            .flat_map(|ticked| ticked.output.coverage.drain(..))
    }

    pub fn reported_views(&self) -> impl Iterator<Item = ReportedView> + '_ {
        self.outputs.iter().flat_map(|ticked| {
            ticked
                .output
                .client
                .views
                .iter()
                .map(move |view| ReportedView {
                    label: ticked.label,
                    view: *view,
                })
        })
    }

    pub fn deliver_generated(
        &mut self,
        label: Entity,
        answer: GenerationAnswer,
        askers: &[CellId],
    ) {
        let Some(last) = askers
            .iter()
            .rev()
            .find(|asker| self.cells.contains_key(asker))
            .copied()
        else {
            self.put_generated(label, answer);
            return;
        };
        for asker in askers.iter().filter(|asker| **asker != last) {
            if let Some(cell) = self.cells.get_mut(asker) {
                cell.generated.push(answer.clone());
            }
        }
        if let Some(cell) = self.cells.get_mut(&last) {
            cell.generated.push(answer);
        }
    }

    fn put_generated(&mut self, label: Entity, answer: GenerationAnswer) {
        if self.save != SavePhase::Closed
            && let GenerationOutcome::Generated(stored) = answer.outcome
            && let Some(dim) = dim_mut(&mut self.dims, &mut self.retiring, label)
            && let Some(owner) = dim.owner()
        {
            dim.send(
                owner,
                StoreInput::Put {
                    key: answer.column,
                    chunk: VersionedChunk {
                        version: ChunkVersion::default(),
                        chunk: *stored,
                    },
                },
            );
        }
    }

    pub(crate) fn take_outputs(&mut self) -> Vec<DimTicked> {
        mem::take(&mut self.outputs)
    }

    #[cfg(feature = "world-access")]
    fn cells_of(&self, label: Entity) -> impl Iterator<Item = CellId> + '_ {
        self.dims
            .get(&label)
            .into_iter()
            .flat_map(|dim| dim.cells.iter().copied())
    }

    fn owner(&self, label: Entity) -> Option<CellId> {
        self.dims
            .get(&label)
            .or_else(|| self.retiring.get(&label).map(|retiring| &retiring.dim))?
            .owner()
    }

    fn route_store_answers(&mut self) {
        self.routed.clear();
        let retiring = self.retiring.values_mut().map(|retiring| &mut retiring.dim);
        for dim in self.dims.values_mut().chain(retiring) {
            for answer in dim.store.answers() {
                let key = *answer.output.key();
                let held = self.wants.remove(&(answer.to, key));
                if let (StoreOutput::Missing { .. }, Some(want)) = (&answer.output, held) {
                    self.routed.push(want);
                }
                if let Some(cell) = self.cells.get_mut(&answer.to) {
                    cell.store_answers.push(answer.output);
                }
            }
        }
    }

    fn tick(
        &mut self,
        autosave: bool,
        mut input: impl FnMut(CellId, Option<SaveRequest>) -> DimInput,
    ) {
        self.settle_closing();
        let players_leave = self
            .retiring
            .values()
            .any(|retiring| retiring.stage == RetireStage::Leaving);
        let save_all =
            matches!(self.save, SavePhase::Requested | SavePhase::LastRequested) && !players_leave;
        let request = match self.save {
            SavePhase::LastRequested if save_all => Some(SaveRequest::Last),
            _ if save_all => Some(SaveRequest::All),
            _ => autosave.then_some(SaveRequest::Dirty),
        };
        self.route_store_answers();
        let worlds = self.worlds.get();
        #[cfg(feature = "world-access")]
        for (_, lent) in mem::take(&mut worlds.lent) {
            worlds.cells.give_back(lent);
        }
        let cells = &mut self.cells;
        let retiring = &self.retiring;
        let ticked = block_on(worlds.cells.tick(self.tick, |cell| {
            let saves_last = cells
                .get(&cell)
                .and_then(|place| retiring.get(&place.label))
                .is_some_and(|retiring| retiring.stage != RetireStage::Leaving);
            let save = if saves_last {
                Some(SaveRequest::Last)
            } else {
                request
            };
            let mut input = input(cell, save);
            if let Some(cell) = cells.get_mut(&cell) {
                input.store_answers = mem::take(&mut cell.store_answers);
                input.generated_answers = mem::take(&mut cell.generated);
            }
            input
        }));
        self.tick = Tick(self.tick.0.wrapping_add(1));
        let outputs = match ticked {
            Ok(outputs) => outputs,
            Err(error) => {
                tracing::error!(%error, "the dimensions did not tick");
                return;
            }
        };
        for retiring in self.retiring.values_mut() {
            retiring.stage = match retiring.stage {
                RetireStage::Leaving => RetireStage::Saving,
                RetireStage::Saving | RetireStage::Saved => RetireStage::Saved,
            };
        }
        for mut ticked in outputs {
            let Some(cell) = self.cells.get(&ticked.cell) else {
                continue;
            };
            hold_wants(&mut self.wants, cell.label, ticked.cell, &mut ticked.output);
            self.outputs.push(DimTicked {
                label: cell.label,
                cell: ticked.cell,
                output: ticked.output,
            });
        }
        self.save_failed |= self
            .outputs
            .iter()
            .any(|ticked| ticked.output.player_save_failed);
        self.send_to_stores();
        if save_all {
            self.flush_stores_and_wait();
        }
    }

    fn flush_stores_and_wait(&mut self) {
        let mut ok = true;
        for closing in &mut self.closing {
            closing.install_pending();
            ok &= block_on(closing.store.flushed());
        }
        for retiring in self.retiring.values_mut() {
            retiring.dim.install_pending();
            retiring.dim.store.request_flush();
            ok &= block_on(retiring.dim.store.flushed());
        }
        self.closing.clear();
        for dim in self.dims.values_mut() {
            dim.install_pending();
            dim.store.request_flush();
        }
        for dim in self.dims.values_mut() {
            ok &= block_on(dim.store.flushed());
        }
        self.save = match self.save {
            SavePhase::LastRequested => SavePhase::Closed,
            _ => SavePhase::Complete,
        };
        self.save_failed |= !ok;
    }

    fn send_to_stores(&mut self) {
        if self.save == SavePhase::Closed {
            return;
        }
        for ticked in &mut self.outputs {
            let Some(dim) = dim_mut(&mut self.dims, &mut self.retiring, ticked.label) else {
                continue;
            };
            let puts = ticked
                .output
                .store_inputs
                .extract_if(.., |input| matches!(input, StoreInput::Put { .. }));
            for input in puts {
                dim.send(ticked.cell, input);
            }
        }
        for ticked in &mut self.outputs {
            let Some(dim) = dim_mut(&mut self.dims, &mut self.retiring, ticked.label) else {
                continue;
            };
            for input in mem::take(&mut ticked.output.store_inputs) {
                dim.send(ticked.cell, input);
            }
        }
    }
}

fn hold_wants(
    wants: &mut FxHashMap<(CellId, ColumnPos), GenerationAsk>,
    label: Entity,
    cell: CellId,
    output: &mut DimOutput,
) {
    output
        .generation_asks
        .retain(|want| match (want.kind, wants.entry((cell, want.column))) {
            (_, Entry::Occupied(mut held)) => {
                let held = held.get_mut();
                held.pin = held.pin.max(want.pin);
                false
            }
            (WantKind::IfMissing, Entry::Vacant(vacant)) => {
                vacant.insert(GenerationAsk {
                    label,
                    cell,
                    column: want.column,
                    pin: want.pin,
                    kind: want.kind,
                });
                false
            }
            (WantKind::PinRaise, Entry::Vacant(_)) => true,
        });
}

fn dim_mut<'a>(
    dims: &'a mut BTreeMap<Entity, Dim>,
    retiring: &'a mut BTreeMap<Entity, Retiring>,
    label: Entity,
) -> Option<&'a mut Dim> {
    match dims.get_mut(&label) {
        Some(dim) => Some(dim),
        None => retiring.get_mut(&label).map(|retiring| &mut retiring.dim),
    }
}

#[cfg(feature = "world-access")]
fn lend(worlds: &mut Worlds, cell: CellId) {
    if worlds.lent.contains_key(&cell) {
        return;
    }
    if let Some(lent) = block_on(worlds.cells.lend(cell)) {
        worlds.lent.insert(cell, lent);
    }
}

struct Globals {
    game_time: GameTime,
    wall_clock: WallClock,
    pause: GamePause,
    birth_clock: BirthClock,
    clocks: Option<WorldClocks>,
    advance_time: AdvanceTime,
    weather: Option<Weather>,
    difficulty: Option<WorldDifficulty>,
    ops: Option<OpList>,
    whitelist: Option<Whitelist>,
    bans: Option<BanList>,
    game_rules: Option<GameRules>,
    tick_state: Option<TickState>,
    registries: Option<Versioned<RegistrySnapshot>>,
    dimensions: Option<RunningDimensions>,
    services_keys: Option<ServicesKeys>,
    measure: Measure,
}

impl Globals {
    fn read(host: &World) -> Self {
        Self {
            game_time: host.get_resource::<GameTime>().copied().unwrap_or_default(),
            wall_clock: host
                .get_resource::<WallClockStart>()
                .copied()
                .unwrap_or_default()
                .now(),
            pause: host
                .get_resource::<GamePause>()
                .copied()
                .unwrap_or_default(),
            birth_clock: host
                .get_resource::<BirthClock>()
                .copied()
                .unwrap_or_default(),
            clocks: changed(host),
            advance_time: host
                .get_resource::<AdvanceTime>()
                .copied()
                .unwrap_or_default(),
            weather: changed(host),
            difficulty: changed(host),
            ops: changed(host),
            whitelist: changed(host),
            bans: changed(host),
            game_rules: changed(host),
            tick_state: changed(host),
            registries: changed(host),
            dimensions: changed(host),
            services_keys: changed(host),
            measure: host
                .get_resource::<DimensionStats>()
                .map_or(Measure::Nothing, DimensionStats::measure),
        }
    }

    fn input(
        &self,
        routed: Option<RoutedInput>,
        players: Option<Vec<RosterRow>>,
        entity_id_grant: Option<EntityIdRange>,
        save: Option<SaveRequest>,
        tick_timing: Option<TickTiming>,
    ) -> DimInput {
        let (control, serverbound, column_requests) = match routed {
            Some(RoutedInput {
                control,
                serverbound,
                column_requests,
                ..
            }) => (control, serverbound, column_requests),
            None => Default::default(),
        };
        DimInput {
            save,
            game_time: self.game_time,
            wall_clock: self.wall_clock,
            pause: self.pause,
            birth_clock: self.birth_clock,
            clocks: self.clocks.clone(),
            advance_time: self.advance_time,
            weather: self.weather,
            difficulty: self.difficulty,
            ops: self.ops.clone(),
            whitelist: self.whitelist.clone(),
            bans: self.bans.clone(),
            game_rules: self.game_rules.clone(),
            tick_state: self.tick_state,
            tick_timing,
            registries: self.registries.clone(),
            dimensions: self.dimensions.clone(),
            services_keys: self.services_keys.clone(),
            players,
            control,
            serverbound,
            entity_id_grant,
            column_requests,
            store_answers: Vec::new(),
            generated_answers: Vec::new(),
            measure: self.measure,
        }
    }
}

fn changed<R: Resource + Clone>(host: &World) -> Option<R> {
    host.get_resource_ref::<R>()
        .filter(bevy_ecs::change_detection::DetectChanges::is_changed)
        .map(|resource| R::clone(&*resource))
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "drives the dimension sub-apps, which need the whole host world"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "ticks every dimension cell once per host tick"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::blocking_in_system,
        reason = "the cells tick in parallel on the task pool, and the host tick ends only after every cell has ticked"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the routed input of the tick moves into the input of the cell of its dimension"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(9))]
pub fn tick_dimensions(world: &mut World) {
    let globals = Globals::read(world);
    let routed: Vec<RoutedInput> = world
        .get_resource_mut::<Messages<RoutedInput>>()
        .map(|mut messages| messages.drain().collect())
        .unwrap_or_default();
    let mut granted = world
        .get_resource_mut::<EntityIdRanges>()
        .map(|mut ranges| ranges.take_granted())
        .unwrap_or_default();
    let Some(cells) = world.get_resource::<DimCells>() else {
        return;
    };
    let mut split: BTreeMap<CellId, CellInput> = BTreeMap::new();
    for routed in routed {
        if !routed.is_empty()
            && let Some(cell) = cells.owner(routed.dim)
        {
            let commands = routed.carries_commands();
            split.insert(cell, CellInput { routed, commands });
        }
    }
    let mut players: FxHashMap<CellId, Vec<RosterRow>> = world
        .get_resource::<PlayerRoster>()
        .map(|roster| {
            let has_commands = |cell: &CellId| split.get(cell).is_some_and(|input| input.commands);
            let waits = |cell: &CellId| !has_commands(cell);
            split
                .keys()
                .copied()
                .filter(has_commands)
                .chain(roster.wanted_by().filter(waits))
                .map(|cell| (cell, roster.others(cell)))
                .collect()
        })
        .unwrap_or_default();
    let tick_timing = split
        .values()
        .any(|input| input.commands)
        .then(|| world.get_resource::<TickPace>().map(TickPace::timing))
        .flatten();
    let autosave = world
        .get_resource::<AutosaveCadence>()
        .is_some_and(AutosaveCadence::is_due);
    if let Some(mut cells) = world.get_resource_mut::<DimCells>() {
        cells.tick(autosave, |cell, save| {
            let input = split.remove(&cell);
            let timing = input
                .as_ref()
                .filter(|input| input.commands)
                .and(tick_timing);
            globals.input(
                input.map(|input| input.routed),
                players.remove(&cell),
                granted.remove(&cell),
                save,
                timing,
            )
        });
    }
}

struct CellInput {
    routed: RoutedInput,
    commands: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_engine_store::{ChunkVersion, StoreOutput};
    use mcrs_minecraft_anvil::StoredSection;
    use mcrs_minecraft_chunk::{ChunkBlocks, VoxelPalette};
    use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
    use mcrs_minecraft_engine_columns::{ColumnWant, GenerationPin};
    use mcrs_minecraft_engine_section::SectionStates;
    use mcrs_minecraft_heightmap::ColumnHeightmapSet;
    use mcrs_voxel::BlockStateId;

    #[test]
    fn a_new_disk_set_before_a_close_in_the_same_frame_waits_for_that_close() {
        let mut labels = World::new();
        let closed = labels.spawn_empty().id();
        let opened = labels.spawn_empty().id();
        let mut cells = DimCells::default();
        cells.add(closed, SubApp::new(), Placement::Inline);
        cells.add(opened, SubApp::new(), Placement::Inline);

        cells.set_disk(opened, ColumnDisk::Memory(MemoryDisk::new()));
        assert!(cells.remove(closed), "the closed dimension had an entry");
        cells.settle_closing();
        assert!(
            cells.dims[&opened].pending.is_some(),
            "the new disk was installed before the closed dimension saved its columns"
        );
    }

    #[test]
    fn a_new_disk_waits_for_the_flush_of_a_closed_store_without_blocking() {
        let mut labels = World::new();
        let closed = labels.spawn_empty().id();
        let opened = labels.spawn_empty().id();
        let mut cells = DimCells::default();
        cells.add(opened, SubApp::new(), Placement::Inline);
        let mut store = SharedStore::new(ColumnDisk::Memory(MemoryDisk::new()), Placement::Inline);
        store.request_flush();
        cells.closing.push(ClosingStore {
            label: closed,
            store,
            pending: None,
        });

        cells.set_disk(opened, ColumnDisk::Memory(MemoryDisk::new()));
        assert_eq!(cells.closing.len(), 1, "set_disk waited for the flush");
        assert!(
            cells.dims[&opened].pending.is_some(),
            "the new disk was installed before the old store flushed"
        );

        cells.settle_closing();
        assert!(cells.closing.is_empty(), "the old store flushed");
        assert!(
            cells.dims[&opened].pending.is_none(),
            "the new disk was not installed after the old store flushed"
        );
    }

    #[test]
    fn a_dimension_that_closes_before_its_disk_is_installed_keeps_its_writes() {
        let mut labels = World::new();
        let closed = labels.spawn_empty().id();
        let mut cells = DimCells::default();
        let cell = cells.add(closed, SubApp::new(), Placement::Inline);
        cells.set_disk(closed, ColumnDisk::Memory(MemoryDisk::new()));
        let key = ColumnPos::new(1, 0);
        let Some(dim) = cells.dims.get_mut(&closed) else {
            panic!("the closed dimension has no entry");
        };
        dim.send(
            cell,
            StoreInput::Put {
                key,
                chunk: VersionedChunk {
                    version: ChunkVersion(1),
                    chunk: column(7),
                },
            },
        );

        assert!(cells.remove(closed), "the closed dimension had an entry");
        for retiring in cells.retiring.values_mut() {
            retiring.stage = RetireStage::Saved;
        }
        cells.retire_saved();
        let [closing] = cells.closing.as_mut_slice() else {
            panic!("the closed dimension has no closing store");
        };
        closing.install_pending();
        closing.store.send(cell, StoreInput::Get { key });
        block_on(closing.store.answered());
        let kept: Vec<i64> = closing
            .store
            .answers()
            .filter_map(|answer| match answer.output {
                StoreOutput::Found { chunk, .. } => Some(chunk.chunk.inhabited_time),
                _ => None,
            })
            .collect();
        assert_eq!(kept, [7], "the write held for the pending disk was lost");
    }

    #[test]
    fn the_last_save_of_a_dimension_writes_the_generated_columns_that_wait_for_landing() {
        const COLUMNS: i32 = 4;
        const SECTIONS_OVER_HALF_A_LANDING: usize = 1_000;
        for close in [true, false] {
            let host = World::new();
            let label = Entity::PLACEHOLDER;
            let mut cells = DimCells::default();
            let (sub_app, _) = crate::dim_tick::tests::column_sub_app();
            let cell = cells.add(label, sub_app, Placement::Inline);
            let globals = Globals::read(&host);
            let tick = |cells: &mut DimCells| {
                cells.tick(false, |_, save| globals.input(None, None, None, save, None));
                cells.take_outputs();
            };
            tick(&mut cells);
            if close {
                assert!(cells.remove(label), "the dimension had an entry");
                tick(&mut cells);
            } else {
                cells.request_last_save();
            }
            let columns: Vec<ColumnPos> = (0..COLUMNS).map(|x| ColumnPos::new(x, 0)).collect();
            for &key in &columns {
                let mut generated = column(7);
                generated.sections = vec![
                    StoredSection::new(
                        ChunkBlocks::new(SectionStates::homogeneous(BlockStateId::AIR)),
                        VoxelPalette::default(),
                        None,
                        None,
                    );
                    SECTIONS_OVER_HALF_A_LANDING
                ];
                let answer = GenerationAnswer {
                    column: key,
                    outcome: GenerationOutcome::Generated(Box::new(generated)),
                };
                cells.deliver_generated(label, answer, &[cell]);
            }
            tick(&mut cells);

            let store = if close {
                cells.retire_saved();
                let [closing] = cells.closing.as_mut_slice() else {
                    panic!("the closed dimension has no closing store");
                };
                &mut closing.store
            } else {
                &mut cells.dims.get_mut(&label).expect("the dimension").store
            };
            for &key in &columns {
                store.send(cell, StoreInput::Get { key });
            }
            block_on(store.answered());
            let mut found: Vec<ColumnPos> = store
                .answers()
                .filter_map(|answer| match answer.output {
                    StoreOutput::Found { key, .. } => Some(key),
                    _ => None,
                })
                .collect();
            found.sort_unstable();
            assert_eq!(found, columns, "close: {close}");
        }
    }

    #[test]
    fn a_save_of_all_columns_writes_the_held_inputs_of_a_closing_dimension() {
        let mut labels = World::new();
        let closed = labels.spawn_empty().id();
        let mut cells = DimCells::default();
        let cell = cells.add(closed, SubApp::new(), Placement::Inline);
        cells.set_disk(closed, ColumnDisk::Memory(MemoryDisk::new()));
        let key = ColumnPos::new(1, 0);
        let Some(dim) = cells.dims.get_mut(&closed) else {
            panic!("the closed dimension has no entry");
        };
        dim.send(
            cell,
            StoreInput::Put {
                key,
                chunk: VersionedChunk {
                    version: ChunkVersion(1),
                    chunk: column(7),
                },
            },
        );
        assert!(cells.remove(closed), "the closed dimension had an entry");

        cells.flush_stores_and_wait();
        assert!(!cells.save_failed(), "the save of all columns failed");
        let Some(retiring) = cells.retiring.get_mut(&closed) else {
            panic!("the closed dimension is no longer retiring");
        };
        retiring.dim.store.send(cell, StoreInput::Get { key });
        block_on(retiring.dim.store.answered());
        let kept: Vec<i64> = retiring
            .dim
            .store
            .answers()
            .filter_map(|answer| match answer.output {
                StoreOutput::Found { chunk, .. } => Some(chunk.chunk.inhabited_time),
                _ => None,
            })
            .collect();
        assert_eq!(kept, [7], "the save of all columns lost the held write");
    }

    #[test]
    fn store_inputs_sent_while_a_disk_is_pending_reach_the_new_store_in_order() {
        let mut labels = World::new();
        let closed = labels.spawn_empty().id();
        let opened = labels.spawn_empty().id();
        let mut cells = DimCells::default();
        let cell = cells.add(opened, SubApp::new(), Placement::Inline);
        let mut store = SharedStore::new(ColumnDisk::Memory(MemoryDisk::new()), Placement::Inline);
        store.request_flush();
        cells.closing.push(ClosingStore {
            label: closed,
            store,
            pending: None,
        });
        cells.set_disk(opened, ColumnDisk::Memory(MemoryDisk::new()));

        let asked = [
            (cell, ColumnPos::new(1, 0)),
            (cell, ColumnPos::new(2, 0)),
            (cell, ColumnPos::new(3, 0)),
        ];
        let Some(dim) = cells.dims.get_mut(&opened) else {
            panic!("the opened dimension has no entry");
        };
        for (from, key) in asked {
            dim.send(from, StoreInput::Get { key });
        }
        block_on(dim.store.answered());
        assert_eq!(
            dim.store.answers().count(),
            0,
            "an input reached a store before the pending disk was installed"
        );

        cells.settle_closing();
        let Some(dim) = cells.dims.get_mut(&opened) else {
            panic!("the opened dimension has no entry");
        };
        block_on(dim.store.answered());
        let answered: Vec<(CellId, ColumnPos)> = dim
            .store
            .answers()
            .filter_map(|answer| match answer.output {
                StoreOutput::Missing { key } => Some((answer.to, key)),
                _ => None,
            })
            .collect();
        assert_eq!(
            answered, asked,
            "the held inputs were not replayed in order to the new store"
        );
    }

    #[test]
    fn a_generated_answer_reaches_each_asker_unwritten_and_is_written_when_nobody_asks() {
        let generated = || GenerationOutcome::Generated(Box::new(column(7)));
        let cases = [
            ("generated with no asker", generated(), 0, 1),
            ("generated for one asker", generated(), 1, 0),
            ("generated for two askers", generated(), 2, 0),
            ("abandoned", GenerationOutcome::Abandoned, 1, 0),
            ("failed", GenerationOutcome::Failed, 0, 0),
        ];
        for (name, outcome, asked, stored) in cases {
            let mut labels = World::new();
            let label = labels.spawn_empty().id();
            let mut cells = DimCells::default();
            let mut askers: Vec<CellId> = (0..2)
                .map(|_| cells.add(label, SubApp::new(), Placement::Inline))
                .collect();
            askers.truncate(asked);
            let Some(dim) = cells.dims.get_mut(&label) else {
                panic!("{name}: the dimension has no entry");
            };
            dim.pending = Some(PendingDisk {
                disk: ColumnDisk::Memory(MemoryDisk::new()),
                held: Vec::new(),
            });
            let key = ColumnPos::new(3, 4);
            cells.deliver_generated(
                label,
                GenerationAnswer {
                    column: key,
                    outcome,
                },
                &askers,
            );

            let puts = cells.dims[&label]
                .pending
                .iter()
                .flat_map(|pending| &pending.held)
                .filter(|held| matches!(held.input, StoreInput::Put { key: put, .. } if put == key))
                .count();
            for asker in &askers {
                let answers =
                    mem::take(&mut cells.cells.get_mut(asker).expect("an asker").generated);
                assert_eq!(answers.len(), 1, "{name}: an asker got no answer");
            }
            assert_eq!(puts, stored, "{name}");
        }
    }

    fn column(inhabited_time: i64) -> StoredColumn {
        let mut column = StoredColumn::new(
            ChunkStatus::Full,
            0,
            ColumnHeightmapSet::new(
                mcrs_minecraft_volume::ColumnLayout::new(0, 1).expect("a column extent"),
            ),
        );
        column.inhabited_time = inhabited_time;
        column
    }

    #[test]
    fn a_want_held_with_a_get_goes_to_the_generator_only_when_the_store_misses_the_column() {
        let label = Entity::PLACEHOLDER;
        let mut cells = DimCells::default();
        let cell = cells.add(label, SubApp::new(), Placement::Inline);
        let missing = ColumnPos::new(0, 0);
        let stored = ColumnPos::new(1, 0);
        let unheld = ColumnPos::new(2, 0);
        let mut output = DimOutput::default();
        output.store_inputs.push(StoreInput::Put {
            key: stored,
            chunk: VersionedChunk {
                version: ChunkVersion(1),
                chunk: column(0),
            },
        });
        cells.outputs.push(DimTicked {
            label,
            cell,
            output,
        });
        cells.send_to_stores();
        cells.outputs.clear();

        let want = |column, pin, kind| ColumnWant { column, pin, kind };
        let mut output = DimOutput {
            generation_asks: vec![
                want(missing, GenerationPin::View, WantKind::IfMissing),
                want(stored, GenerationPin::View, WantKind::IfMissing),
                want(missing, GenerationPin::Ticket, WantKind::PinRaise),
                want(unheld, GenerationPin::Ticket, WantKind::PinRaise),
            ],
            ..DimOutput::default()
        };
        hold_wants(&mut cells.wants, label, cell, &mut output);
        assert_eq!(
            output.generation_asks,
            [want(unheld, GenerationPin::Ticket, WantKind::PinRaise)],
            "a held want absorbs its raise, and a raise of nothing held goes on to the generator"
        );

        let Some(dim) = cells.dims.get_mut(&label) else {
            panic!("the dimension has no entry");
        };
        for key in [missing, stored] {
            dim.send(cell, StoreInput::Get { key });
        }
        block_on(dim.store.answered());
        cells.route_store_answers();

        let routed: Vec<(ColumnPos, GenerationPin, WantKind)> = cells
            .take_generation_asks(label)
            .map(|ask| (ask.column, ask.pin, ask.kind))
            .collect();
        assert_eq!(
            routed,
            [(missing, GenerationPin::Ticket, WantKind::IfMissing)],
            "only the missing column goes to the generator, with its raised pin"
        );
        assert!(
            cells.wants.is_empty(),
            "an answer of the store ends the want of its column"
        );
        let delivered: Vec<ColumnPos> = cells
            .cells
            .get(&cell)
            .map(|place| {
                place
                    .store_answers
                    .iter()
                    .filter_map(|answer| match answer {
                        StoreOutput::Found { key, .. } => Some(*key),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            (
                delivered,
                cells
                    .cells
                    .get(&cell)
                    .map(|place| place.store_answers.len())
            ),
            (vec![stored], Some(2)),
            "the cell gets each answer of the store, the routed miss too"
        );
    }
}
