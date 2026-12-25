use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::pin::pin;

use bevy_app::{App, Last, MainScheduleOrder, Plugin, SubApp};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::{Mut, World};
use bevy_platform::cell::SyncCell;
use bevy_tasks::AsyncComputeTaskPool;
use bevy_tasks::block_on;
use bevy_tasks::futures::check_ready;
use mcrs_engine_cell::{CellId, Cells, Tick};
use mcrs_engine_link::StageHost;
use mcrs_engine_store::{
    Backing, ChunkVersion, SharedStore, StoreInput, StoreOutput, VersionedChunk,
};
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_block::{BlockTablesPlugin, DimensionBlockRules};
use mcrs_minecraft_engine_column_lifecycle::ColumnCoverage;
use mcrs_minecraft_environment::{AdvanceTime, WorldClocks};
use mcrs_minecraft_region_disk::RegionDisk;
use mcrs_voxel::ColumnPos;
use rustc_hash::FxHashMap;

use crate::autosave::AutosaveCadence;
use crate::dim_opening::Openings;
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
        app.init_resource::<Openings>();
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

    fn cleanup(&self, app: &mut App) {
        if !app.world().contains_resource::<DimensionBlockRules>() {
            let inert = BlockTablesPlugin::INERT;
            inert.build(app);
            inert.finish(app);
        }
    }
}

#[derive(Resource)]
pub struct DimCells {
    worlds: SyncCell<Worlds>,
    dims: BTreeMap<Entity, Dim>,
    retiring: BTreeMap<Entity, Retiring>,
    closing: Vec<ClosingStore>,
    cells: BTreeMap<CellId, Cell>,
    awake: BTreeSet<CellId>,
    shared: SharedChanges,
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
    store: SharedStore<RegionDisk, CellId>,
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
    fn into_store(mut self) -> SharedStore<RegionDisk, CellId> {
        for HeldInput { from, input } in self.held {
            self.store.send(from, input);
        }
        self.store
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
    store: SharedStore<RegionDisk, CellId>,
    pending: Option<PendingDisk>,
}

struct PendingDisk {
    store: SharedStore<RegionDisk, CellId>,
    held: Vec<HeldInput>,
}

struct HeldInput {
    from: CellId,
    input: ColumnStoreInput,
}

struct Cell {
    label: Entity,
    unsent_from: Tick,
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
            awake: BTreeSet::new(),
            shared: SharedChanges::default(),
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
    fn new(store: StageHost<'_>) -> Self {
        Self {
            cells: Vec::new(),
            store: SharedStore::new(Backing::None, store),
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
    pub(crate) fn add<'a>(
        &mut self,
        label: Entity,
        sub_app: SubApp,
        unsent_from: Tick,
        world: impl Into<StageHost<'a>>,
        store: impl Into<StageHost<'a>>,
    ) -> CellId {
        let cell = self
            .worlds
            .get()
            .cells
            .add(dim_tick::dim_world(sub_app), world);
        self.cells.insert(
            cell,
            Cell {
                label,
                unsent_from,
                store_answers: Vec::new(),
                generated: Vec::new(),
            },
        );
        self.awake.insert(cell);
        self.dims
            .entry(label)
            .or_insert_with(|| Dim::new(store.into()))
            .cells
            .push(cell);
        cell
    }

    pub(crate) fn next_tick(&self) -> Tick {
        self.tick
    }

    pub(crate) fn saves_last(&self) -> bool {
        matches!(self.save, SavePhase::LastRequested | SavePhase::Closed)
    }

    pub(crate) fn set_disk<'a>(
        &mut self,
        label: Entity,
        disk: Backing<RegionDisk>,
        store: impl Into<StageHost<'a>>,
    ) {
        if let Some(dim) = self.dims.get_mut(&label) {
            dim.pending = Some(PendingDisk {
                store: SharedStore::new(disk, store),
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

    pub(crate) fn retire_saved(&mut self, pool: Option<&AsyncComputeTaskPool>) -> Vec<Retired> {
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
                self.awake.remove(&cell);
                self.wants.retain(|&(held, _), _| held != cell);
                #[cfg(feature = "world-access")]
                worlds.lent.remove(&cell);
                let world = worlds.cells.remove(cell);
                match pool {
                    Some(pool) => pool.spawn(async move { drop(world.await) }).detach(),
                    None => drop(block_on(world)),
                }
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
                self.awake.insert(*asker);
            }
        }
        if let Some(cell) = self.cells.get_mut(&last) {
            cell.generated.push(answer);
            self.awake.insert(last);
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
                    self.awake.insert(answer.to);
                }
            }
        }
    }

    fn wake(&mut self, cells: impl IntoIterator<Item = CellId>) {
        let known = &self.cells;
        self.awake
            .extend(cells.into_iter().filter(|cell| known.contains_key(cell)));
    }

    fn wake_all(&mut self) {
        self.awake.extend(self.cells.keys());
    }

    fn note_changes(&mut self, host: &World) -> SharedChanges {
        self.shared.note(host, self.tick);
        self.shared
    }

    fn tick(
        &mut self,
        autosave: bool,
        mut input: impl FnMut(CellId, Tick, Option<SaveRequest>) -> DimInput,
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
        if request.is_some() {
            self.wake_all();
        }
        let closing_cells = self
            .retiring
            .values()
            .flat_map(|retiring| &retiring.dim.cells);
        self.awake.extend(closing_cells);
        let worlds = self.worlds.get();
        #[cfg(feature = "world-access")]
        for (cell, lent) in mem::take(&mut worlds.lent) {
            self.awake.insert(cell);
            worlds.cells.give_back(lent);
        }
        let cells = &mut self.cells;
        let retiring = &self.retiring;
        let tick = self.tick;
        let next_tick = Tick(tick.0.wrapping_add(1));
        let ticked = block_on(worlds.cells.tick(tick, &self.awake, |cell| {
            let place = cells.get_mut(&cell);
            let saves_last = place
                .as_ref()
                .and_then(|place| retiring.get(&place.label))
                .is_some_and(|retiring| retiring.stage != RetireStage::Leaving);
            let save = if saves_last {
                Some(SaveRequest::Last)
            } else {
                request
            };
            let Some(place) = place else {
                return input(cell, tick, save);
            };
            let mut input = input(cell, place.unsent_from, save);
            place.unsent_from = next_tick;
            input.store_answers = mem::take(&mut place.store_answers);
            input.generated_answers = mem::take(&mut place.generated);
            input
        }));
        self.tick = next_tick;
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
            if ticked.output.idle {
                self.awake.remove(&ticked.cell);
            }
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

#[derive(Clone, Copy, Default)]
struct SharedChanges {
    clocks: Option<Tick>,
    weather: Option<Tick>,
    difficulty: Option<Tick>,
    ops: Option<Tick>,
    whitelist: Option<Tick>,
    bans: Option<Tick>,
    game_rules: Option<Tick>,
    tick_state: Option<Tick>,
    dimensions: Option<Tick>,
    services_keys: Option<Tick>,
}

impl SharedChanges {
    fn note(&mut self, host: &World, tick: Tick) {
        note_change::<WorldClocks>(&mut self.clocks, host, tick);
        note_change::<Weather>(&mut self.weather, host, tick);
        note_change::<WorldDifficulty>(&mut self.difficulty, host, tick);
        note_change::<OpList>(&mut self.ops, host, tick);
        note_change::<Whitelist>(&mut self.whitelist, host, tick);
        note_change::<BanList>(&mut self.bans, host, tick);
        note_change::<GameRules>(&mut self.game_rules, host, tick);
        note_change::<TickState>(&mut self.tick_state, host, tick);
        note_change::<RunningDimensions>(&mut self.dimensions, host, tick);
        note_change::<ServicesKeys>(&mut self.services_keys, host, tick);
    }
}

fn note_change<R: Resource>(changed: &mut Option<Tick>, host: &World, tick: Tick) {
    if host
        .get_resource_ref::<R>()
        .is_some_and(|resource| resource.is_changed())
    {
        *changed = Some(tick);
    }
}

struct Globals<'h> {
    host: &'h World,
    changes: SharedChanges,
    game_time: GameTime,
    wall_clock: WallClock,
    pause: GamePause,
    birth_clock: BirthClock,
    advance_time: AdvanceTime,
    measure: Measure,
}

impl<'h> Globals<'h> {
    fn read(host: &'h World, changes: SharedChanges) -> Self {
        Self {
            host,
            changes,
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
            advance_time: host
                .get_resource::<AdvanceTime>()
                .copied()
                .unwrap_or_default(),
            measure: host
                .get_resource::<DimensionStats>()
                .map_or(Measure::Nothing, DimensionStats::measure),
        }
    }

    fn input(
        &self,
        unsent_from: Tick,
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
        let changes = &self.changes;
        DimInput {
            save,
            game_time: self.game_time,
            wall_clock: self.wall_clock,
            pause: self.pause,
            birth_clock: self.birth_clock,
            clocks: self.unsent(changes.clocks, unsent_from),
            advance_time: self.advance_time,
            weather: self.unsent(changes.weather, unsent_from),
            difficulty: self.unsent(changes.difficulty, unsent_from),
            ops: self.unsent(changes.ops, unsent_from),
            whitelist: self.unsent(changes.whitelist, unsent_from),
            bans: self.unsent(changes.bans, unsent_from),
            game_rules: self.unsent(changes.game_rules, unsent_from),
            tick_state: self.unsent(changes.tick_state, unsent_from),
            tick_timing,
            dimensions: self.unsent(changes.dimensions, unsent_from),
            services_keys: self.unsent(changes.services_keys, unsent_from),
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

    fn unsent<R: Resource + Clone>(&self, changed: Option<Tick>, unsent_from: Tick) -> Option<R> {
        changed
            .filter(|&tick| tick >= unsent_from)
            .and_then(|_| self.host.get_resource::<R>())
            .cloned()
    }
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
        reason = "ticks each dimension cell that is awake once per host tick"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::blocking_in_system,
        reason = "the cells tick in parallel on the task pool, and the host tick ends only after every awake cell has ticked"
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
    world.try_resource_scope(|host, mut cells: Mut<DimCells>| {
        let globals = Globals::read(host, cells.note_changes(host));
        cells.wake(split.keys().copied());
        cells.wake(players.keys().copied());
        cells.wake(granted.keys().copied());
        if globals.measure == Measure::TickAndLoad {
            cells.wake_all();
        }
        cells.tick(autosave, |cell, unsent_from, save| {
            let input = split.remove(&cell);
            let timing = input
                .as_ref()
                .filter(|input| input.commands)
                .and(tick_timing);
            globals.input(
                unsent_from,
                input.map(|input| input.routed),
                players.remove(&cell),
                granted.remove(&cell),
                save,
                timing,
            )
        });
    });
}

struct CellInput {
    routed: RoutedInput,
    commands: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::MessageRegistry;
    use mcrs_engine_link::Placement;
    use mcrs_engine_store::{ChunkVersion, StoreOutput};
    use mcrs_minecraft_anvil::{StoredColumn, StoredSection};
    use mcrs_minecraft_chunk::{ChunkBlocks, VoxelPalette};
    use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
    use mcrs_minecraft_engine_bus::ColumnRequest;
    use mcrs_minecraft_engine_columns::{ColumnWant, GenerationPin};
    use mcrs_minecraft_engine_section::SectionStates;
    use mcrs_minecraft_heightmap::ColumnHeightmapSet;
    use mcrs_voxel::BlockStateId;

    #[test]
    fn an_idle_dimension_gets_no_input_until_a_routed_input_wakes_it() {
        let mut host = World::new();
        let label = host.spawn_empty().id();
        let mut cells = DimCells::default();
        cells.add(
            label,
            SubApp::new(),
            Tick(0),
            Placement::Inline,
            Placement::Inline,
        );
        host.insert_resource(cells);
        MessageRegistry::register_message::<RoutedInput>(&mut host);
        let ticked = |host: &mut World| {
            tick_dimensions(host);
            host.resource_mut::<DimCells>().take_outputs().len()
        };

        let after_start: Vec<usize> = (0..4).map(|_| ticked(&mut host)).collect();
        let mut routed = RoutedInput::new(label);
        routed
            .column_requests
            .push(ColumnRequest::Drop(ColumnPos::new(0, 0)));
        host.write_message(routed);
        let after_input: Vec<usize> = (0..3).map(|_| ticked(&mut host)).collect();

        assert_eq!(
            (after_start, after_input),
            (vec![1, 1, 0, 0], vec![1, 0, 0]),
            "the start and one idle tick, then one tick for the routed input"
        );
    }

    #[test]
    fn a_new_disk_set_before_a_close_in_the_same_frame_waits_for_that_close() {
        let mut labels = World::new();
        let closed = labels.spawn_empty().id();
        let opened = labels.spawn_empty().id();
        let mut cells = DimCells::default();
        cells.add(
            closed,
            SubApp::new(),
            Tick(0),
            Placement::Inline,
            Placement::Thread,
        );
        cells.add(
            opened,
            SubApp::new(),
            Tick(0),
            Placement::Inline,
            Placement::Thread,
        );

        cells.set_disk(opened, Backing::None, Placement::Thread);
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
        cells.add(
            opened,
            SubApp::new(),
            Tick(0),
            Placement::Inline,
            Placement::Thread,
        );
        let mut store = SharedStore::new(Backing::None, Placement::Inline);
        store.request_flush();
        cells.closing.push(ClosingStore {
            label: closed,
            store,
            pending: None,
        });

        cells.set_disk(opened, Backing::None, Placement::Thread);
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
        let cell = cells.add(
            closed,
            SubApp::new(),
            Tick(0),
            Placement::Inline,
            Placement::Thread,
        );
        cells.set_disk(closed, Backing::None, Placement::Thread);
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
        cells.retire_saved(None);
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
            let cell = cells.add(
                label,
                sub_app,
                Tick(0),
                Placement::Inline,
                Placement::Thread,
            );
            let globals = Globals::read(&host, cells.note_changes(&host));
            let tick = |cells: &mut DimCells| {
                cells.tick(false, |_, unsent_from, save| {
                    globals.input(unsent_from, None, None, None, save, None)
                });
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
                cells.retire_saved(None);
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
        let cell = cells.add(
            closed,
            SubApp::new(),
            Tick(0),
            Placement::Inline,
            Placement::Thread,
        );
        cells.set_disk(closed, Backing::None, Placement::Thread);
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
        let cell = cells.add(
            opened,
            SubApp::new(),
            Tick(0),
            Placement::Inline,
            Placement::Thread,
        );
        let mut store = SharedStore::new(Backing::None, Placement::Inline);
        store.request_flush();
        cells.closing.push(ClosingStore {
            label: closed,
            store,
            pending: None,
        });
        cells.set_disk(opened, Backing::None, Placement::Thread);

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
                .map(|_| {
                    cells.add(
                        label,
                        SubApp::new(),
                        Tick(0),
                        Placement::Inline,
                        Placement::Thread,
                    )
                })
                .collect();
            askers.truncate(asked);
            let Some(dim) = cells.dims.get_mut(&label) else {
                panic!("{name}: the dimension has no entry");
            };
            dim.pending = Some(PendingDisk {
                store: SharedStore::new(Backing::None, Placement::Thread),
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
        let cell = cells.add(
            label,
            SubApp::new(),
            Tick(0),
            Placement::Inline,
            Placement::Thread,
        );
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
