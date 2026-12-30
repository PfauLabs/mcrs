use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::path::PathBuf;
use std::pin::pin;

use bevy_app::SubApp;
use bevy_ecs::change_detection::{DetectChanges, Mut};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use bevy_platform::cell::SyncCell;
use bevy_tasks::AsyncComputeTaskPool;
use bevy_tasks::block_on;
use bevy_tasks::futures::check_ready;
use mcrs_engine_cell::{Cells, Tick};
use mcrs_engine_link::StageHost;
use mcrs_engine_store::{
    ChunkVersion, FlushTicket, SharedStore, StoreInput, StoreOutput, VersionedChunk,
};
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_column_lifecycle::ColumnCoverage;
use mcrs_minecraft_environment::{AdvanceTime, WorldClocks};
use mcrs_minecraft_region_disk::RegionDisk;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::Autosave;
use mcrs_voxel::ColumnPos;
use rustc_hash::FxHashMap;

use crate::autosave::AutosaveCadence;
use crate::dim_tick;
use crate::dim_tick::{DimInput, DimOutput, DimWorld};
use crate::dimension_door::{WorldSpawn, evicted_to};
use crate::dimension_stats::{DimensionStats, Measure};
use crate::roster::PlayerRoster;
use mcrs_minecraft_engine_access::{BanList, Whitelist};
use mcrs_minecraft_engine_bus::{GameTime, PlayerView, WallClock};
use mcrs_minecraft_engine_channel::{OnlinePlayers, RosterRow, RoutedInput};
use mcrs_minecraft_engine_columns::{
    ColumnStoreOutput, GenerationAnswer, GenerationAsk, GenerationOutcome, SaveRequest, WantKind,
};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_dimensions::DimensionAnswer;
use mcrs_minecraft_engine_shared::{OpList, WallClockStart, Weather};
use mcrs_minecraft_engine_tick::{BirthClock, GamePause, TickPace, TickState, TickTiming};
use mcrs_minecraft_profile_key::ServicesKeys;
use mcrs_minecraft_volume::ColumnLayout;

#[derive(Resource, Debug, Default)]
pub(crate) struct ClosingDimensions(pub(crate) Vec<Entity>);

#[derive(Resource)]
pub struct DimCells {
    worlds: SyncCell<Worlds>,
    dims: BTreeMap<Entity, Dim>,
    retiring: BTreeMap<Entity, Retiring>,
    closing: Vec<ClosingStore>,
    awake: BTreeSet<Entity>,
    shared: SharedChanges,
    tick: Tick,
    outputs: Vec<DimTicked>,
    saving: BTreeMap<Entity, DimSave>,
    ended_closes: Vec<EndedClose>,
    wants: FxHashMap<(Entity, ColumnPos), GenerationAsk>,
    routed: Vec<GenerationAsk>,
    save: SavePhase,
    save_failed: bool,
    closes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SavePhase {
    Idle,
    Requested,
    Complete,
    LastRequested,
    Closed,
}

struct DimSave {
    flush: Option<FlushTicket>,
    players: PlayerFiles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlayerFiles {
    Writing,
    Written,
    Failed,
}

pub(crate) struct EndedClose {
    pub(crate) label: Entity,
    pub(crate) written: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportedView {
    pub label: Entity,
    pub view: PlayerView,
}

struct ClosingStore {
    label: Entity,
    dim: Dim,
    began: u64,
    flush: FlushTicket,
}

struct Retiring {
    dim: Dim,
    began: u64,
    stage: RetireStage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RetireStage {
    Leaving,
    Saving,
    Saved,
}

pub(crate) struct Dim {
    key: ResourceKeyBuf<Dimension>,
    columns: Option<PathBuf>,
    opened: u64,
    unsent_from: Tick,
    layout: ColumnLayout,
    store_answers: Vec<ColumnStoreOutput>,
    generated: Vec<GenerationAnswer>,
    dimension_answers: Vec<DimensionAnswer>,
    store: SharedStore<RegionDisk>,
}

impl Default for DimCells {
    fn default() -> Self {
        Self {
            worlds: SyncCell::new(Worlds::default()),
            dims: BTreeMap::new(),
            retiring: BTreeMap::new(),
            closing: Vec::new(),
            awake: BTreeSet::new(),
            shared: SharedChanges::default(),
            tick: Tick::default(),
            outputs: Vec::new(),
            saving: BTreeMap::new(),
            ended_closes: Vec::new(),
            wants: FxHashMap::default(),
            routed: Vec::new(),
            save: SavePhase::Idle,
            save_failed: false,
            closes: 0,
        }
    }
}

impl Dim {
    pub(crate) fn new(
        key: ResourceKeyBuf<Dimension>,
        columns: Option<PathBuf>,
        store: SharedStore<RegionDisk>,
        unsent_from: Tick,
        layout: ColumnLayout,
    ) -> Self {
        Self {
            key,
            columns,
            opened: 0,
            unsent_from,
            layout,
            store_answers: Vec::new(),
            generated: Vec::new(),
            dimension_answers: Vec::new(),
            store,
        }
    }

    fn admit(&self, column: ColumnPos, outcome: GenerationOutcome) -> GenerationOutcome {
        let GenerationOutcome::Generated(stored) = &outcome else {
            return outcome;
        };
        let first = self.layout.index_of(stored.min_section_y);
        let rows = self.layout.section_ys().len();
        if first.is_some_and(|first| stored.sections.len() <= rows - first) {
            return outcome;
        }
        tracing::error!(
            ?column,
            min_section_y = stored.min_section_y,
            sections = stored.sections.len(),
            layout = ?self.layout,
            "a generated column has sections outside its dimension"
        );
        GenerationOutcome::Failed
    }
}

#[derive(Default)]
struct Worlds {
    cells: Cells<DimWorld>,
    #[cfg(feature = "world-access")]
    lent: BTreeMap<Entity, mcrs_engine_cell::Lent<DimWorld>>,
}

pub(crate) struct DimTicked {
    pub(crate) label: Entity,
    pub(crate) output: DimOutput,
}

impl DimCells {
    pub(crate) fn add<'a>(
        &mut self,
        label: Entity,
        sub_app: SubApp,
        world: impl Into<StageHost<'a>>,
        mut dim: Dim,
    ) {
        let added = self
            .worlds
            .get()
            .cells
            .add(label, dim_tick::dim_world(sub_app), world);
        if let Err(error) = added {
            tracing::error!("the dimension does not open: {error}");
            return;
        }
        self.awake.insert(label);
        dim.opened = self.closes;
        self.dims.insert(label, dim);
    }

    pub(crate) fn next_tick(&self) -> Tick {
        self.tick
    }

    pub(crate) fn saves_last(&self) -> bool {
        matches!(self.save, SavePhase::LastRequested | SavePhase::Closed)
    }

    pub(crate) fn remove(&mut self, label: Entity) -> bool {
        let Some(dim) = self.dims.remove(&label) else {
            return false;
        };
        self.retiring.insert(
            label,
            Retiring {
                dim,
                began: self.closes,
                stage: RetireStage::Leaving,
            },
        );
        self.closes += 1;
        true
    }

    pub(crate) fn key(&self, label: Entity) -> Option<&ResourceKeyBuf<Dimension>> {
        let retiring = || self.retiring.get(&label).map(|retiring| &retiring.dim);
        self.dims.get(&label).or_else(retiring).map(|dim| &dim.key)
    }

    pub(crate) fn holds_writes_of(&self, key: &ResourceKeyBuf<Dimension>) -> bool {
        let retiring = self.retiring.values().map(|retiring| &retiring.dim);
        let closing = self.closing.iter().map(|closing| &closing.dim);
        self.dims
            .values()
            .chain(retiring)
            .chain(closing)
            .any(|dim| dim.key == *key)
    }

    pub(crate) fn retire_saved(&mut self, pool: Option<&AsyncComputeTaskPool>) -> Vec<Entity> {
        let mut retired = Vec::new();
        let saved = self
            .retiring
            .extract_if(.., |_, retiring| retiring.stage == RetireStage::Saved);
        let worlds = self.worlds.get();
        for (label, retiring) in saved {
            let Retiring { mut dim, began, .. } = retiring;
            self.awake.remove(&label);
            self.wants.retain(|&(held, _), _| held != label);
            #[cfg(feature = "world-access")]
            if let Some(lent) = worlds.lent.remove(&label) {
                worlds.cells.give_back(lent);
            }
            let world = worlds.cells.remove(label);
            match pool {
                Some(pool) => pool.spawn(async move { drop(world.await) }).detach(),
                None => drop(block_on(world)),
            }
            let flush = dim.store.request_flush();
            self.closing.push(ClosingStore {
                label,
                dim,
                began,
                flush,
            });
            retired.push(label);
        }
        retired
    }

    fn settle_closing(&mut self) {
        for mut closing in mem::take(&mut self.closing) {
            let ended = check_ready(&mut pin!(closing.dim.store.flushed(closing.flush)));
            if let Some(written) = ended {
                self.end_close(closing.label, written);
            } else {
                self.closing.push(closing);
            }
        }
        self.release_disks();
    }

    fn release_disks(&mut self) {
        let retiring = self.retiring.values();
        let retiring = retiring.map(|retiring| (retiring.began, &retiring.dim));
        let closing = self.closing.iter();
        let closing = closing.map(|closing| (closing.began, &closing.dim));
        let closes: Vec<(u64, PathBuf)> = retiring
            .chain(closing)
            .filter_map(|(began, dim)| Some((began, dim.columns.clone()?)))
            .collect();
        let retiring = self.retiring.values_mut();
        let closing = self.closing.iter_mut();
        for dim in self
            .dims
            .values_mut()
            .chain(retiring.map(|retiring| &mut retiring.dim))
            .chain(closing.map(|closing| &mut closing.dim))
        {
            let waits = closes.iter().any(|(began, columns)| {
                *began < dim.opened && dim.columns.as_ref() == Some(columns)
            });
            if !waits {
                dim.store.release();
            }
        }
    }

    fn end_close(&mut self, label: Entity, written: bool) {
        if !written {
            tracing::error!(
                ?label,
                "the columns of a closed dimension were not all written"
            );
            self.save_failed = true;
        }
        self.ended_closes.push(EndedClose { label, written });
    }

    pub(crate) fn any_close_ended(&self) -> bool {
        !self.ended_closes.is_empty()
    }

    pub(crate) fn take_ended_closes(&mut self) -> Vec<EndedClose> {
        mem::take(&mut self.ended_closes)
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
    pub fn cell_sub_apps_mut(&mut self, label: Entity) -> Option<&mut SubApp> {
        if !self.dims.contains_key(&label) {
            return None;
        }
        let worlds = self.worlds.get();
        lend(worlds, label);
        worlds
            .lent
            .get_mut(&label)
            .map(|lent| lent.world_mut().sub_app_mut())
    }

    #[cfg(feature = "world-access")]
    pub fn sub_apps_mut(&mut self) -> impl Iterator<Item = &mut SubApp> {
        let worlds = self.worlds.get();
        for &label in self.dims.keys().chain(self.retiring.keys()) {
            lend(worlds, label);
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
    }

    pub(crate) fn request_save(&mut self, label: Entity) {
        self.saving.insert(
            label,
            DimSave {
                flush: None,
                players: PlayerFiles::Writing,
            },
        );
    }

    pub(crate) fn saved(&mut self, label: Entity) -> Option<bool> {
        let written = match (self.dims.get_mut(&label), self.saving.get(&label)) {
            (Some(dim), Some(save)) => match save.players {
                PlayerFiles::Writing => return None,
                PlayerFiles::Failed => false,
                PlayerFiles::Written => check_ready(&mut pin!(dim.store.flushed(save.flush?)))?,
            },
            _ => false,
        };
        self.saving.remove(&label);
        Some(written)
    }

    fn flush_saving(&mut self) {
        for (label, save) in &mut self.saving {
            if save.flush.is_none()
                && let Some(dim) = self.dims.get_mut(label)
            {
                save.flush = Some(dim.store.request_flush());
            }
        }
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
                ticked
                    .output
                    .generation_asks
                    .drain(..)
                    .map(move |want| GenerationAsk {
                        label,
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
    ) -> impl Iterator<Item = Vec<ColumnPos>> + '_ {
        self.outputs
            .iter_mut()
            .filter(move |ticked| ticked.label == label)
            .filter_map(|ticked| ticked.output.load_centres.take())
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

    pub fn deliver_generated(&mut self, label: Entity, answer: GenerationAnswer) {
        let GenerationAnswer { column, outcome } = answer;
        if let Some(dim) = dim_mut(&mut self.dims, &mut self.retiring, label) {
            let outcome = dim.admit(column, outcome);
            dim.generated.push(GenerationAnswer { column, outcome });
            self.awake.insert(label);
        }
    }

    pub(crate) fn deliver_dimension_answer(&mut self, label: Entity, answer: DimensionAnswer) {
        if let Some(dim) = dim_mut(&mut self.dims, &mut self.retiring, label) {
            dim.dimension_answers.push(answer);
            self.awake.insert(label);
        }
    }

    pub fn put_generated(&mut self, label: Entity, answer: GenerationAnswer) {
        let GenerationAnswer { column, outcome } = answer;
        if self.save != SavePhase::Closed
            && let Some(dim) = dim_mut(&mut self.dims, &mut self.retiring, label)
            && let GenerationOutcome::Generated(stored) = dim.admit(column, outcome)
        {
            dim.store.send(StoreInput::Put {
                key: column,
                chunk: VersionedChunk {
                    version: ChunkVersion::default(),
                    chunk: *stored,
                },
            });
        }
    }

    pub(crate) fn holds_writes(&self, label: Entity) -> bool {
        self.dims.contains_key(&label)
            || self.retiring.contains_key(&label)
            || self.closing.iter().any(|closing| closing.label == label)
    }

    pub(crate) fn take_outputs(&mut self) -> Vec<DimTicked> {
        mem::take(&mut self.outputs)
    }

    fn holds(&self, label: Entity) -> bool {
        self.dims.contains_key(&label) || self.retiring.contains_key(&label)
    }

    fn route_store_answers(&mut self) {
        self.routed.clear();
        let dims = self.dims.iter_mut().map(|(&label, dim)| (label, dim));
        let retiring = self
            .retiring
            .iter_mut()
            .map(|(&label, retiring)| (label, &mut retiring.dim));
        for (label, dim) in dims.chain(retiring) {
            for answer in dim.store.answers() {
                let key = *answer.key();
                let held = self.wants.remove(&(label, key));
                if let (StoreOutput::Missing { .. }, Some(want)) = (&answer, held) {
                    self.routed.push(want);
                }
                dim.store_answers.push(answer);
                self.awake.insert(label);
            }
        }
    }

    fn wake(&mut self, labels: impl IntoIterator<Item = Entity>) {
        for label in labels {
            if self.holds(label) {
                self.awake.insert(label);
            }
        }
    }

    fn wake_all(&mut self) {
        self.awake.extend(self.dims.keys());
        self.awake.extend(self.retiring.keys());
    }

    fn note_changes(&mut self, host: &World) -> SharedChanges {
        self.shared.note(host, self.tick);
        self.shared
    }

    fn tick(
        &mut self,
        autosave: impl Fn(Entity) -> Option<SaveRequest>,
        mut input: impl FnMut(Entity, Tick, Option<SaveRequest>) -> DimInput,
    ) {
        self.settle_closing();
        let players_leave = self
            .retiring
            .values()
            .any(|retiring| retiring.stage == RetireStage::Leaving);
        let save_all =
            matches!(self.save, SavePhase::Requested | SavePhase::LastRequested) && !players_leave;
        self.route_store_answers();
        if save_all {
            self.wake_all();
        }
        let autosaved = self.dims.keys().chain(self.retiring.keys());
        self.awake
            .extend(autosaved.filter(|&&label| autosave(label).is_some()));
        self.awake.extend(self.retiring.keys());
        let requested = self
            .saving
            .iter()
            .filter(|(label, save)| save.flush.is_none() && self.dims.contains_key(*label))
            .map(|(label, _)| *label);
        self.awake.extend(requested);
        let worlds = self.worlds.get();
        #[cfg(feature = "world-access")]
        for (label, lent) in mem::take(&mut worlds.lent) {
            self.awake.insert(label);
            worlds.cells.give_back(lent);
        }
        let dims = &mut self.dims;
        let retiring = &mut self.retiring;
        let saving = &self.saving;
        let phase = self.save;
        let tick = self.tick;
        let next_tick = Tick(tick.0.wrapping_add(1));
        let ticked = block_on(worlds.cells.tick(tick, &self.awake, |label| {
            let saves_last = retiring
                .get(&label)
                .is_some_and(|retiring| retiring.stage != RetireStage::Leaving);
            let save = if saves_last || (save_all && phase == SavePhase::LastRequested) {
                Some(SaveRequest::Last)
            } else if save_all {
                Some(SaveRequest::All)
            } else if saving.get(&label).is_some_and(|save| save.flush.is_none()) {
                Some(SaveRequest::Dirty)
            } else {
                autosave(label)
            };
            let Some(dim) = dim_mut(dims, retiring, label) else {
                return input(label, tick, save);
            };
            let mut input = input(label, dim.unsent_from, save);
            dim.unsent_from = next_tick;
            input.store_answers = mem::take(&mut dim.store_answers);
            input.generated_answers = mem::take(&mut dim.generated);
            input.dimension_answers = mem::take(&mut dim.dimension_answers);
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
            if let Some(save) = self.saving.get_mut(&ticked.cell)
                && save.players == PlayerFiles::Writing
            {
                if ticked.output.player_save_failed {
                    save.players = PlayerFiles::Failed;
                } else if !ticked.output.player_files_wait {
                    save.players = PlayerFiles::Written;
                }
            }
            hold_wants(&mut self.wants, ticked.cell, &mut ticked.output);
            self.outputs.push(DimTicked {
                label: ticked.cell,
                output: ticked.output,
            });
        }
        self.save_failed |= phase != SavePhase::Idle
            && self
                .outputs
                .iter()
                .any(|ticked| ticked.output.player_save_failed);
        self.send_to_stores();
        self.flush_saving();
        if save_all {
            self.flush_stores_and_wait();
        }
    }

    fn flush_stores_and_wait(&mut self) {
        for mut closing in mem::take(&mut self.closing) {
            closing.dim.store.release();
            let written = block_on(closing.dim.store.flushed(closing.flush));
            self.end_close(closing.label, written);
        }
        for Retiring { dim, .. } in self.retiring.values_mut() {
            dim.store.release();
            let flush = dim.store.request_flush();
            self.save_failed |= !block_on(dim.store.flushed(flush));
        }
        let flushes: Vec<_> = self
            .dims
            .values_mut()
            .map(|dim| {
                dim.store.release();
                (dim.store.request_flush(), &mut dim.store)
            })
            .collect();
        for (flush, store) in flushes {
            self.save_failed |= !block_on(store.flushed(flush));
        }
        self.save = match self.save {
            SavePhase::LastRequested => SavePhase::Closed,
            _ => SavePhase::Complete,
        };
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
                dim.store.send(input);
            }
        }
        for ticked in &mut self.outputs {
            let Some(dim) = dim_mut(&mut self.dims, &mut self.retiring, ticked.label) else {
                continue;
            };
            for input in mem::take(&mut ticked.output.store_inputs) {
                dim.store.send(input);
            }
        }
    }
}

fn hold_wants(
    wants: &mut FxHashMap<(Entity, ColumnPos), GenerationAsk>,
    label: Entity,
    output: &mut DimOutput,
) {
    output.generation_asks.retain(
        |want| match (want.kind, wants.entry((label, want.column))) {
            (_, Entry::Occupied(mut held)) => {
                let held = held.get_mut();
                held.pin = held.pin.max(want.pin);
                false
            }
            (WantKind::IfMissing, Entry::Vacant(vacant)) => {
                vacant.insert(GenerationAsk {
                    label,
                    column: want.column,
                    pin: want.pin,
                    kind: want.kind,
                });
                false
            }
            (WantKind::PinRaise, Entry::Vacant(_)) => true,
        },
    );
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
fn lend(worlds: &mut Worlds, label: Entity) {
    if worlds.lent.contains_key(&label) {
        return;
    }
    if let Some(lent) = block_on(worlds.cells.lend(label)) {
        worlds.lent.insert(label, lent);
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
        save: Option<SaveRequest>,
        tick_timing: Option<TickTiming>,
        evict_to: Option<WorldSpawn>,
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
            column_requests,
            store_answers: Vec::new(),
            generated_answers: Vec::new(),
            dimension_answers: Vec::new(),
            evict_to,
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

pub fn tick_dimensions(world: &mut World) {
    let routed: Vec<RoutedInput> = world
        .get_resource_mut::<Messages<RoutedInput>>()
        .map(|mut messages| messages.drain().collect())
        .unwrap_or_default();
    let Some(cells) = world.get_resource::<DimCells>() else {
        return;
    };
    let mut split: BTreeMap<Entity, CellInput> = BTreeMap::new();
    for routed in routed {
        if !routed.is_empty() && cells.holds(routed.dim) {
            let commands = routed.carries_commands();
            split.insert(routed.dim, CellInput { routed, commands });
        }
    }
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
        let roster = host.get_resource::<PlayerRoster>();
        let seeing = roster.zip(host.get_resource::<OnlinePlayers>());
        cells.wake(split.keys().copied());
        cells.wake(roster.into_iter().flat_map(PlayerRoster::wanted_by));
        if globals.measure == Measure::TickAndLoad {
            cells.wake_all();
        }
        let periodic = |label| {
            autosave.then(|| match host.get::<Autosave>(label) {
                Some(Autosave::Off) => SaveRequest::Players,
                Some(Autosave::On) | None => SaveRequest::Dirty,
            })
        };
        cells.tick(periodic, |label, unsent_from, save| {
            let input = split.remove(&label);
            let commands = input.as_ref().is_some_and(|input| input.commands);
            let players = seeing.and_then(|(roster, online)| {
                (commands || roster.wants_others(label)).then(|| roster.others(label, online))
            });
            let timing = commands.then_some(tick_timing).flatten();
            globals.input(
                unsent_from,
                input.map(|input| input.routed),
                players,
                save,
                timing,
                evicted_to(host, label),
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
    use mcrs_engine_store::Backing;
    use mcrs_minecraft_anvil::{StoredColumn, StoredSection};
    use mcrs_minecraft_chunk::{ChunkBlocks, VoxelPalette};
    use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
    use mcrs_minecraft_engine_bus::ColumnRequest;
    use mcrs_minecraft_engine_columns::{ColumnWant, GenerationPin};
    use mcrs_minecraft_engine_section::SectionStates;
    use mcrs_minecraft_heightmap::ColumnHeightmapSet;
    use mcrs_voxel::BlockStateId;

    fn one_section() -> ColumnLayout {
        ColumnLayout::new(0, 1).expect("a column extent")
    }

    fn dim(layout: ColumnLayout, store: SharedStore<RegionDisk>) -> Dim {
        let key = "test:plot".parse().expect("a dimension key");
        Dim::new(key, Some("plot/region".into()), store, Tick(0), layout)
    }

    fn close_with_a_flush(cells: &mut DimCells, label: Entity) {
        let store = SharedStore::new(Backing::None, Placement::Inline);
        let mut dim = dim(one_section(), store);
        let flush = dim.store.request_flush();
        cells.closing.push(ClosingStore {
            label,
            dim,
            began: cells.closes,
            flush,
        });
        cells.closes += 1;
    }

    fn reaches_disk(cells: &mut DimCells, label: Entity) -> bool {
        let store = &mut cells.dims.get_mut(&label).expect("the dimension").store;
        store.send(StoreInput::Get {
            key: ColumnPos::new(0, 0),
        });
        block_on(store.answered());
        store.answers().count() > 0
    }

    #[test]
    fn a_save_while_an_earlier_close_holds_the_disk_asks_once_and_answers_once() {
        let mut host = World::new();
        let closed = host.spawn_empty().id();
        let saved = host.spawn_empty().id();
        let mut cells = DimCells::default();
        for label in [closed, saved] {
            let store = SharedStore::held(Backing::None, Placement::Inline);
            let dim = dim(one_section(), store);
            cells.add(label, SubApp::new(), Placement::Inline, dim);
            if label == closed {
                assert!(cells.remove(closed), "the closed dimension had an entry");
            }
        }
        cells.request_save(saved);
        let globals = Globals::read(&host, cells.note_changes(&host));
        let mut asked = Vec::new();
        let mut tick = |cells: &mut DimCells| {
            cells.tick(
                |_| None,
                |label, unsent_from, save| {
                    if label == saved {
                        asked.extend(save);
                    }
                    globals.input(unsent_from, None, None, save, None, None)
                },
            );
            cells.take_outputs();
        };
        for _ in 0..3 {
            tick(&mut cells);
            assert_eq!(cells.saved(saved), None, "the disk is still held");
        }
        cells.retire_saved(None);
        tick(&mut cells);
        assert_eq!(cells.saved(saved), Some(true));
        assert!(cells.saving.is_empty(), "the answered save waits again");
        assert_eq!(asked, [SaveRequest::Dirty]);
    }

    fn air_sections(count: u32) -> Vec<StoredSection> {
        (0..count)
            .map(|_| {
                StoredSection::new(
                    ChunkBlocks::new(SectionStates::homogeneous(BlockStateId::AIR)),
                    VoxelPalette::default(),
                    None,
                    None,
                )
            })
            .collect()
    }

    #[test]
    fn an_idle_dimension_gets_no_input_until_a_routed_input_wakes_it() {
        let mut host = World::new();
        let label = host.spawn_empty().id();
        let mut cells = DimCells::default();
        cells.add(
            label,
            SubApp::new(),
            Placement::Inline,
            dim(
                one_section(),
                SharedStore::new(Backing::None, Placement::Inline),
            ),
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
    fn a_disk_waits_only_for_the_closes_of_its_folder_that_began_before_it_opened() {
        for (folder, closed_first, waits) in [
            ("plot/region", true, true),
            ("plot/region", false, false),
            ("other/region", true, false),
        ] {
            let mut labels = World::new();
            let closed = labels.spawn_empty().id();
            let opened = labels.spawn_empty().id();
            let mut cells = DimCells::default();
            let store = SharedStore::new(Backing::None, Placement::Thread);
            cells.add(
                closed,
                SubApp::new(),
                Placement::Inline,
                dim(one_section(), store),
            );
            if closed_first {
                assert!(cells.remove(closed), "the closed dimension had an entry");
            }
            let store = SharedStore::held(Backing::None, Placement::Thread);
            let held = Dim {
                columns: Some(folder.into()),
                ..dim(one_section(), store)
            };
            cells.add(opened, SubApp::new(), Placement::Inline, held);
            if !closed_first {
                assert!(cells.remove(closed), "the closed dimension had an entry");
            }

            cells.settle_closing();
            assert_eq!(
                !reaches_disk(&mut cells, opened),
                waits,
                "{folder}, closed first: {closed_first}"
            );
        }
    }

    #[test]
    fn a_new_disk_waits_for_the_flush_of_a_closed_store_without_blocking() {
        let mut labels = World::new();
        let closed = labels.spawn_empty().id();
        let opened = labels.spawn_empty().id();
        let mut cells = DimCells::default();
        close_with_a_flush(&mut cells, closed);
        cells.add(
            opened,
            SubApp::new(),
            Placement::Inline,
            dim(
                one_section(),
                SharedStore::held(Backing::None, Placement::Thread),
            ),
        );

        assert!(
            !reaches_disk(&mut cells, opened),
            "the new disk was installed before the old store flushed"
        );

        cells.settle_closing();
        assert!(cells.closing.is_empty(), "the old store flushed");
        assert!(
            reaches_disk(&mut cells, opened),
            "the new disk was not installed after the old store flushed"
        );
    }

    #[test]
    fn a_close_that_failed_before_the_final_save_fails_that_save() {
        let mut cells = DimCells::default();
        cells.end_close(Entity::PLACEHOLDER, false);

        cells.request_save_all();
        cells.request_last_save();
        cells.flush_stores_and_wait();

        assert!(cells.save_failed());
    }

    #[test]
    fn a_removed_dimension_holds_the_writes_of_its_key_until_its_flush_ends() {
        let mut labels = World::new();
        let label = labels.spawn_empty().id();
        let mut cells = DimCells::default();
        let store = SharedStore::held(Backing::None, Placement::Thread);
        let dim = dim(one_section(), store);
        let key = dim.key.clone();
        cells.add(label, SubApp::new(), Placement::Inline, dim);

        assert!(cells.remove(label), "the dimension had an entry");
        for retiring in cells.retiring.values_mut() {
            retiring.stage = RetireStage::Saved;
        }
        cells.retire_saved(None);
        assert!(cells.holds_writes_of(&key), "the flush did not end");

        cells.flush_stores_and_wait();
        assert!(!cells.holds_writes_of(&key), "the flush ended");
    }

    #[test]
    fn a_dimension_that_closes_before_its_disk_is_installed_keeps_its_writes() {
        let mut labels = World::new();
        let closed = labels.spawn_empty().id();
        let mut cells = DimCells::default();
        cells.add(
            closed,
            SubApp::new(),
            Placement::Inline,
            dim(
                one_section(),
                SharedStore::held(Backing::None, Placement::Thread),
            ),
        );
        let key = ColumnPos::new(1, 0);
        let Some(dim) = cells.dims.get_mut(&closed) else {
            panic!("the closed dimension has no entry");
        };
        dim.store.send(StoreInput::Put {
            key,
            chunk: VersionedChunk {
                version: ChunkVersion(1),
                chunk: column(7),
            },
        });

        assert!(cells.remove(closed), "the closed dimension had an entry");
        for retiring in cells.retiring.values_mut() {
            retiring.stage = RetireStage::Saved;
        }
        cells.retire_saved(None);
        let [closing] = cells.closing.as_mut_slice() else {
            panic!("the closed dimension has no closing store");
        };
        closing.dim.store.release();
        closing.dim.store.send(StoreInput::Get { key });
        block_on(closing.dim.store.answered());
        let kept: Vec<i64> = closing
            .dim
            .store
            .answers()
            .filter_map(|answer| match answer {
                StoreOutput::Found { chunk, .. } => Some(chunk.chunk.inhabited_time),
                _ => None,
            })
            .collect();
        assert_eq!(kept, [7], "the write held for the pending disk was lost");
    }

    #[test]
    fn the_last_save_of_a_dimension_writes_the_generated_columns_that_wait_for_landing() {
        const COLUMNS: i32 = 4;
        const SECTIONS_OVER_HALF_A_LANDING: u32 = 1_000;
        for close in [true, false] {
            let host = World::new();
            let label = Entity::PLACEHOLDER;
            let mut cells = DimCells::default();
            let (sub_app, _) = crate::dim_tick::tests::column_sub_app();
            cells.add(
                label,
                sub_app,
                Placement::Inline,
                dim(
                    ColumnLayout::new(0, SECTIONS_OVER_HALF_A_LANDING).expect("a column extent"),
                    SharedStore::new(Backing::None, Placement::Thread),
                ),
            );
            let globals = Globals::read(&host, cells.note_changes(&host));
            let tick = |cells: &mut DimCells| {
                cells.tick(
                    |_| None,
                    |_, unsent_from, save| globals.input(unsent_from, None, None, save, None, None),
                );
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
                generated.sections = air_sections(SECTIONS_OVER_HALF_A_LANDING);
                let answer = GenerationAnswer {
                    column: key,
                    outcome: GenerationOutcome::Generated(Box::new(generated)),
                };
                cells.deliver_generated(label, answer);
            }
            tick(&mut cells);

            let store = if close {
                cells.retire_saved(None);
                let [closing] = cells.closing.as_mut_slice() else {
                    panic!("the closed dimension has no closing store");
                };
                &mut closing.dim.store
            } else {
                &mut cells.dims.get_mut(&label).expect("the dimension").store
            };
            for &key in &columns {
                store.send(StoreInput::Get { key });
            }
            block_on(store.answered());
            let mut found: Vec<ColumnPos> = store
                .answers()
                .filter_map(|answer| match answer {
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
        cells.add(
            closed,
            SubApp::new(),
            Placement::Inline,
            dim(
                one_section(),
                SharedStore::held(Backing::None, Placement::Thread),
            ),
        );
        let key = ColumnPos::new(1, 0);
        let Some(dim) = cells.dims.get_mut(&closed) else {
            panic!("the closed dimension has no entry");
        };
        dim.store.send(StoreInput::Put {
            key,
            chunk: VersionedChunk {
                version: ChunkVersion(1),
                chunk: column(7),
            },
        });
        assert!(cells.remove(closed), "the closed dimension had an entry");

        cells.flush_stores_and_wait();
        assert!(!cells.save_failed(), "the save of all columns failed");
        let Some(retiring) = cells.retiring.get_mut(&closed) else {
            panic!("the closed dimension is no longer retiring");
        };
        retiring.dim.store.send(StoreInput::Get { key });
        block_on(retiring.dim.store.answered());
        let kept: Vec<i64> = retiring
            .dim
            .store
            .answers()
            .filter_map(|answer| match answer {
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
        close_with_a_flush(&mut cells, closed);
        cells.add(
            opened,
            SubApp::new(),
            Placement::Inline,
            dim(
                one_section(),
                SharedStore::held(Backing::None, Placement::Thread),
            ),
        );

        let asked = [
            ColumnPos::new(1, 0),
            ColumnPos::new(2, 0),
            ColumnPos::new(3, 0),
        ];
        let Some(dim) = cells.dims.get_mut(&opened) else {
            panic!("the opened dimension has no entry");
        };
        for key in asked {
            dim.store.send(StoreInput::Get { key });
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
        let answered: Vec<ColumnPos> = dim
            .store
            .answers()
            .filter_map(|answer| match answer {
                StoreOutput::Missing { key } => Some(key),
                _ => None,
            })
            .collect();
        assert_eq!(
            answered, asked,
            "the held inputs were not replayed in order to the new store"
        );
    }

    #[test]
    fn a_generated_answer_reaches_the_waiting_dimension_unwritten_and_is_written_when_nobody_waits()
    {
        let generated = || GenerationOutcome::Generated(Box::new(column(7)));
        let cases = [
            ("generated that nobody waits for", generated(), false, 1),
            (
                "generated that the dimension waits for",
                generated(),
                true,
                0,
            ),
            ("abandoned", GenerationOutcome::Abandoned, true, 0),
            ("failed", GenerationOutcome::Failed, false, 0),
        ];
        for (name, outcome, waited, stored) in cases {
            let mut labels = World::new();
            let label = labels.spawn_empty().id();
            let mut cells = DimCells::default();
            cells.add(
                label,
                SubApp::new(),
                Placement::Inline,
                dim(
                    one_section(),
                    SharedStore::new(Backing::None, Placement::Thread),
                ),
            );
            let key = ColumnPos::new(3, 4);
            let answer = GenerationAnswer {
                column: key,
                outcome,
            };
            if waited {
                cells.deliver_generated(label, answer);
            } else {
                cells.put_generated(label, answer);
            }

            let dim = cells.dims.get_mut(&label).expect("the dimension");
            dim.store.send(StoreInput::Get { key });
            block_on(dim.store.answered());
            let puts = dim
                .store
                .answers()
                .filter(|answer| matches!(answer, StoreOutput::Found { .. }))
                .count();
            assert_eq!(
                cells.dims[&label].generated.len(),
                usize::from(waited),
                "{name}: the dimension got the wrong answers"
            );
            assert_eq!(puts, stored, "{name}");
        }
    }

    #[test]
    fn a_generated_column_with_sections_outside_the_dimension_fails_and_is_not_written() {
        for (min_section_y, sections, fits) in [
            (0, 2, true),
            (1, 1, true),
            (0, 3, false),
            (1, 2, false),
            (-1, 2, false),
        ] {
            let label = Entity::PLACEHOLDER;
            let mut cells = DimCells::default();
            cells.add(
                label,
                SubApp::new(),
                Placement::Inline,
                dim(
                    ColumnLayout::new(0, 2).expect("a column extent"),
                    SharedStore::new(Backing::None, Placement::Inline),
                ),
            );
            let key = ColumnPos::new(0, 0);
            let generated = || {
                let mut generated = column(7);
                generated.min_section_y = min_section_y;
                generated.sections = air_sections(sections);
                GenerationAnswer {
                    column: key,
                    outcome: GenerationOutcome::Generated(Box::new(generated)),
                }
            };
            cells.deliver_generated(label, generated());
            cells.put_generated(label, generated());

            let dim = cells.dims.get_mut(&label).expect("the dimension");
            let [answer] = dim.generated.as_slice() else {
                panic!("one answer for {sections} sections from {min_section_y}");
            };
            assert!(
                matches!(
                    (fits, &answer.outcome),
                    (true, GenerationOutcome::Generated(_)) | (false, GenerationOutcome::Failed)
                ),
                "{sections} sections from {min_section_y}: {:?}",
                answer.outcome
            );
            dim.store.send(StoreInput::Get { key });
            block_on(dim.store.answered());
            let written = dim
                .store
                .answers()
                .any(|answer| matches!(answer, StoreOutput::Found { .. }));
            assert_eq!(written, fits, "{sections} sections from {min_section_y}");
        }
    }

    fn column(inhabited_time: i64) -> StoredColumn {
        let mut column =
            StoredColumn::new(ChunkStatus::Full, 0, ColumnHeightmapSet::new(one_section()));
        column.inhabited_time = inhabited_time;
        column
    }

    #[test]
    fn a_want_held_with_a_get_goes_to_the_generator_only_when_the_store_misses_the_column() {
        let label = Entity::PLACEHOLDER;
        let mut cells = DimCells::default();
        cells.add(
            label,
            SubApp::new(),
            Placement::Inline,
            dim(
                one_section(),
                SharedStore::new(Backing::None, Placement::Thread),
            ),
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
        cells.outputs.push(DimTicked { label, output });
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
        hold_wants(&mut cells.wants, label, &mut output);
        assert_eq!(
            output.generation_asks,
            [want(unheld, GenerationPin::Ticket, WantKind::PinRaise)],
            "a held want absorbs its raise, and a raise of nothing held goes on to the generator"
        );

        let Some(dim) = cells.dims.get_mut(&label) else {
            panic!("the dimension has no entry");
        };
        for key in [missing, stored] {
            dim.store.send(StoreInput::Get { key });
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
            .dims
            .get(&label)
            .map(|dim| {
                dim.store_answers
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
                cells.dims.get(&label).map(|dim| dim.store_answers.len())
            ),
            (vec![stored], Some(2)),
            "the cell gets each answer of the store, the routed miss too"
        );
    }
}
