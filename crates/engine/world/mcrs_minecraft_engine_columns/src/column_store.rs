use std::cmp::Reverse;
use std::collections::VecDeque;
use std::collections::hash_map::Entry;
use std::mem;
use std::vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Resource;
use mcrs_engine_store::{ChunkVersion, StoreInput, StoreOutput, VersionedChunk};
use mcrs_voxel::{ColumnPos, RegionPos};
use rustc_hash::FxHashMap;

use crate::column_generation::{
    ColumnWant, GenerationAnswer, GenerationOutcome, GenerationPin, WantKind,
};
use mcrs_minecraft_anvil::{StoredColumn, StoredSection};
use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_chunk::{LightStorage, PalettedContainer};
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
use mcrs_minecraft_engine_section::air_section;
use mcrs_minecraft_engine_session::min_column_distance;
use mcrs_minecraft_heightmap::ColumnHeightmapSet;
use mcrs_minecraft_volume::ColumnLayout;

pub type ColumnStoreInput = StoreInput<ColumnPos, StoredColumn>;

pub type ColumnStoreOutput = StoreOutput<ColumnPos, StoredColumn>;

const ARRIVED_BYTES_BUDGET: usize = 256 << 20;

#[derive(Clone, Copy, Debug)]
struct ArrivedBudget(usize);

impl Default for ArrivedBudget {
    fn default() -> Self {
        Self(ARRIVED_BYTES_BUDGET)
    }
}

const FIRST_DECODED_BYTES: usize = 320 << 10;
const DECODED_AVERAGE_WEIGHT: usize = 8;

#[derive(Clone, Copy, Debug)]
struct DecodedBytes(usize);

impl Default for DecodedBytes {
    fn default() -> Self {
        Self(FIRST_DECODED_BYTES)
    }
}

impl DecodedBytes {
    fn record(&mut self, bytes: usize) {
        self.0 = (self.0 - self.0 / DECODED_AVERAGE_WEIGHT)
            .saturating_add(bytes / DECODED_AVERAGE_WEIGHT);
    }
}

const SUPPLY_REPORT_PASSES: u64 = 20;

#[derive(Debug, Default, PartialEq)]
struct SupplyTally {
    passes: u64,
    store_answers: u64,
    generated: u64,
    asks: u64,
    landed: u64,
    landed_in_pass: u64,
    landed_max: u64,
    landed_units: u64,
    budget_units: u64,
    waiting_max: usize,
    arrived_bytes_max: usize,
}

fn count(items: usize) -> u64 {
    u64::try_from(items).unwrap_or(u64::MAX)
}

#[derive(Resource, Default)]
pub struct ColumnStoreLink {
    sent: Vec<ColumnStoreInput>,
    answers: Vec<Arrived>,
    arrivals: u64,
    arrived_bytes: usize,
    arrived_budget: ArrivedBudget,
    gets_in_flight: usize,
    decoded_bytes: DecodedBytes,
    written: ChunkVersion,
    pub(crate) reads: FxHashMap<ColumnPos, ColumnRead>,
    pub(crate) viewed: Vec<ViewedColumn>,
    pub(crate) fetched: VecDeque<FetchedColumn>,
    written_columns: FxHashMap<ColumnPos, ChunkVersion>,
    generation: Generation,
    generation_asks: Vec<ColumnWant>,
    refused: FxHashMap<ColumnPos, Vec<Entity>>,
    written_checks: Vec<ColumnPos>,
    held_gets: VecDeque<ColumnPos>,
    gets_by_column: FxHashMap<ColumnPos, u32>,
    supply: SupplyTally,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Generation {
    #[default]
    Off,
    World,
    Air {
        layout: ColumnLayout,
        biome: u8,
    },
}

impl Generation {
    fn fill_missing(self, answer: ColumnStoreOutput) -> ColumnStoreOutput {
        match (self, answer) {
            (Self::Air { layout, biome }, StoreOutput::Missing { key }) => StoreOutput::Found {
                key,
                chunk: VersionedChunk {
                    version: ChunkVersion::default(),
                    chunk: air_column(layout, biome),
                },
            },
            (_, answer) => answer,
        }
    }
}

pub(crate) struct ColumnRead {
    pub(crate) sections: Vec<Entity>,
    pub(crate) from: ReadFrom,
    want: Option<GenerationPin>,
    get: GetTurn,
    saved: SavedColumn,
    last_probe: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GetTurn {
    Sent,
    Held,
    Answered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SavedColumn {
    Unknown,
    Unreadable,
    Probed,
}

impl ColumnRead {
    fn new() -> Self {
        Self {
            sections: Vec::new(),
            from: ReadFrom::Store,
            want: None,
            get: GetTurn::Sent,
            saved: SavedColumn::Unknown,
            last_probe: 0,
        }
    }
}

pub(crate) enum Answer {
    Stored(Box<ColumnStoreOutput>),
    Generated(GenerationAnswer),
}

impl Answer {
    fn column(&self) -> ColumnPos {
        match self {
            Self::Stored(output) => *output.key(),
            Self::Generated(answer) => answer.column,
        }
    }

    fn found(&self) -> Option<&StoredColumn> {
        match self {
            Self::Stored(output) => match output.as_ref() {
                StoreOutput::Found { chunk, .. } => Some(&chunk.chunk),
                StoreOutput::Missing { .. } | StoreOutput::Unreadable { .. } => None,
            },
            Self::Generated(GenerationAnswer {
                outcome: GenerationOutcome::Generated(column),
                ..
            }) => Some(column),
            Self::Generated(_) => None,
        }
    }
}

pub(crate) struct Arrived {
    pub(crate) answer: Answer,
    bytes: usize,
    sequence: u64,
    distance: i32,
}

impl Arrived {
    fn new(answer: Answer, sequence: u64) -> Self {
        Self {
            bytes: answer.found().map_or(0, column_bytes),
            answer,
            sequence,
            distance: 0,
        }
    }
}

fn landing_units(column: &StoredColumn) -> u64 {
    [
        column.sections.len(),
        column.block_entities.len(),
        column.unknown_block_entities.len(),
    ]
    .into_iter()
    .fold(0, |units, items| units.saturating_add(count(items)))
}

fn column_bytes(column: &StoredColumn) -> usize {
    let maps = &column.heightmaps;
    let heights = [
        &maps.surface.0,
        &maps.solid.0,
        &maps.motion.0,
        &maps.no_leaves.0,
    ]
    .map(|heights| size_of_val(heights.raw_longs()));
    let rows = [
        size_of_val(column.block_entities.as_slice()),
        size_of_val(column.unknown_block_entities.as_slice()),
        size_of_val(column.ticks.block.as_slice()),
        size_of_val(column.ticks.fluid.as_slice()),
    ];
    column
        .sections
        .iter()
        .map(section_bytes)
        .chain(heights)
        .chain(rows)
        .fold(size_of::<StoredColumn>(), usize::saturating_add)
}

fn section_bytes(section: &StoredSection) -> usize {
    let blocks = match &section.blocks.0.0 {
        PalettedContainer::Homogeneous(_) => 0,
        PalettedContainer::Heterogeneous(data) => size_of_val(&**data),
    };
    let biomes = match &section.biomes.0 {
        PalettedContainer::Homogeneous(_) => 0,
        PalettedContainer::Heterogeneous(data) => size_of_val(&**data),
    };
    let light = [
        section.block_light.as_ref().map(|light| &light.0),
        section.sky_light.as_ref().map(|light| &light.0),
    ]
    .into_iter()
    .map(|light| match light {
        Some(LightStorage::Dense(nibbles)) => size_of_val(&**nibbles),
        _ => 0,
    })
    .fold(0, usize::saturating_add);
    [size_of::<StoredSection>(), blocks, biomes, light]
        .into_iter()
        .fold(0, usize::saturating_add)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadFrom {
    Store,
    Generation,
}

pub struct ViewedColumn {
    pub column: ColumnPos,
    pub stored: StoredColumn,
    pub delivery: Delivery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Version,
    Light,
}

pub(crate) struct FetchedColumn {
    pub(crate) column: ColumnPos,
    pub(crate) found: Result<VersionedChunk<StoredColumn>, NoColumn>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoColumn {
    AskAgain,
    Refused,
}

fn air_column(layout: ColumnLayout, biome: u8) -> StoredColumn {
    let mut column = StoredColumn::new(
        ChunkStatus::Full,
        layout.min_section_y(),
        ColumnHeightmapSet::new(layout),
    );
    let section = StoredSection::new(air_section(), BiomePalette::homogeneous(biome), None, None);
    column
        .sections
        .extend(layout.section_ys().map(|_| section.clone()));
    column
}

impl ColumnStoreLink {
    pub fn generate_through_world(&mut self) {
        self.generation = Generation::World;
    }

    pub fn fill_missing_with_air(&mut self, layout: ColumnLayout, biome: u8) {
        self.generation = Generation::Air { layout, biome };
    }

    #[must_use]
    pub fn generates(&self) -> bool {
        self.generation == Generation::World
    }

    #[cfg(test)]
    pub(crate) fn with_arrived_budget(mut self, bytes: usize) -> Self {
        self.arrived_budget = ArrivedBudget(bytes);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_decoded_bytes(mut self, bytes: usize) -> Self {
        self.decoded_bytes = DecodedBytes(bytes);
        self
    }

    #[cfg(test)]
    pub(crate) fn arrived_bytes(&self) -> usize {
        self.arrived_bytes
    }

    pub fn take_generation_asks(&mut self, out: &mut Vec<ColumnWant>) {
        self.supply.asks = self
            .supply
            .asks
            .saturating_add(count(self.generation_asks.len()));
        out.append(&mut self.generation_asks);
    }

    fn read_generated(&mut self, column: ColumnPos) -> bool {
        let Some(read) = self.reads.get_mut(&column) else {
            return false;
        };
        if read.want.is_none() {
            return false;
        }
        read.from = ReadFrom::Generation;
        read.saved = SavedColumn::Unknown;
        true
    }

    pub fn is_idle(&self) -> bool {
        self.sent.is_empty()
            && self.answers.is_empty()
            && self.reads.is_empty()
            && self.viewed.is_empty()
            && self.fetched.is_empty()
            && self.generation_asks.is_empty()
            && self.written_checks.is_empty()
    }

    #[must_use]
    pub fn pending_columns(&self) -> usize {
        self.reads.len().saturating_add(self.fetched.len())
    }

    pub(crate) fn last_written(&self, column: ColumnPos) -> Option<ChunkVersion> {
        self.written_columns.get(&column).copied()
    }

    pub fn take_sent(&mut self, out: &mut Vec<ColumnStoreInput>) {
        out.append(&mut self.sent);
    }

    pub fn receive(&mut self, answers: Vec<ColumnStoreOutput>) {
        self.supply.store_answers = self
            .supply
            .store_answers
            .saturating_add(count(answers.len()));
        self.gets_in_flight = self.gets_in_flight.saturating_sub(answers.len());
        let generation = self.generation;
        self.arrive(
            answers
                .into_iter()
                .map(|answer| Answer::Stored(Box::new(generation.fill_missing(answer)))),
        );
    }

    pub fn receive_generated(&mut self, answers: Vec<GenerationAnswer>) {
        self.supply.generated = self.supply.generated.saturating_add(count(answers.len()));
        self.arrive(answers.into_iter().map(Answer::Generated));
    }

    fn arrive(&mut self, answers: impl Iterator<Item = Answer>) {
        for answer in answers {
            let arrived = Arrived::new(answer, self.arrivals);
            self.arrivals = self.arrivals.wrapping_add(1);
            self.arrived_bytes = self.arrived_bytes.saturating_add(arrived.bytes);
            if let Answer::Stored(output) = &arrived.answer
                && matches!(**output, StoreOutput::Found { .. })
            {
                self.decoded_bytes.record(arrived.bytes);
            }
            self.answers.push(arrived);
        }
        self.supply.arrived_bytes_max = self.supply.arrived_bytes_max.max(self.arrived_bytes);
    }

    #[must_use]
    pub fn has_arrived(&self) -> bool {
        !self.answers.is_empty()
    }

    pub(crate) fn take_landing(
        &mut self,
        budget: u64,
        centres: &[ColumnPos],
        out: &mut Vec<Arrived>,
    ) -> u64 {
        for arrived in &mut self.answers {
            arrived.distance = min_column_distance(&arrived.answer.column(), centres);
        }
        self.answers.sort_unstable_by_key(|arrived| {
            Reverse((arrived.distance, arrived.answer.column(), arrived.sequence))
        });
        let reads = &self.reads;
        let units = |answer: &Answer| {
            let into_sections = reads
                .get(&answer.column())
                .is_some_and(|read| !read.sections.is_empty());
            answer
                .found()
                .filter(|_| into_sections)
                .map_or(0, landing_units)
        };
        let mut spent: u64 = 0;
        while let Some(arrived) = self
            .answers
            .pop_if(|next| spent == 0 || spent.saturating_add(units(&next.answer)) <= budget)
        {
            spent = spent.saturating_add(units(&arrived.answer));
            self.arrived_bytes = self.arrived_bytes.saturating_sub(arrived.bytes);
            out.push(arrived);
        }
        self.supply.landed_units = self.supply.landed_units.saturating_add(spent);
        self.supply.budget_units = budget;
        spent
    }

    pub(crate) fn read_stored(
        &mut self,
        answer: ColumnStoreOutput,
    ) -> Option<(ColumnPos, Option<VersionedChunk<StoredColumn>>)> {
        let column = *answer.key();
        self.note_answered(column);
        if !self.awaits_store(column) {
            return None;
        }
        let found = match answer {
            StoreOutput::Unreadable { .. } => {
                self.await_retry(column);
                return None;
            }
            StoreOutput::Found { chunk, .. } => Some(chunk),
            StoreOutput::Missing { .. } => None,
        };
        self.read_recovered_region(column);
        (found.is_some() || !self.read_generated(column)).then_some((column, found))
    }

    pub(crate) fn awaits_generation(&self, column: ColumnPos) -> bool {
        self.reads
            .get(&column)
            .is_some_and(|read| read.from == ReadFrom::Generation)
    }

    fn awaits_store(&self, column: ColumnPos) -> bool {
        !self.gets_by_column.contains_key(&column)
            && self
                .reads
                .get(&column)
                .is_some_and(|read| read.from == ReadFrom::Store && read.get == GetTurn::Sent)
    }

    fn await_retry(&mut self, column: ColumnPos) {
        if let Some(read) = self.reads.get_mut(&column) {
            read.get = GetTurn::Answered;
            read.saved = SavedColumn::Unreadable;
            read.want = None;
        }
    }

    fn read_recovered_region(&mut self, readable: ColumnPos) {
        let probed = self
            .reads
            .get(&readable)
            .is_some_and(|read| read.saved == SavedColumn::Probed);
        if !probed {
            return;
        }
        let region = RegionPos::from(readable);
        for local_z in 0..=RegionPos::MASK as i32 {
            for local_x in 0..=RegionPos::MASK as i32 {
                let column = region.column_at(local_x, local_z);
                if self
                    .reads
                    .get(&column)
                    .is_some_and(|read| read.get == GetTurn::Answered)
                {
                    self.get_from_store(column);
                }
            }
        }
    }

    pub(crate) fn last_probe(&self, column: ColumnPos) -> u64 {
        self.reads.get(&column).map_or(0, |read| read.last_probe)
    }

    pub(crate) fn probe(&mut self, column: ColumnPos, at: u64) {
        if let Some(read) = self.reads.get_mut(&column) {
            read.saved = SavedColumn::Probed;
            read.last_probe = at;
            self.get_from_store(column);
        }
    }

    pub(crate) fn unreadable_columns(&self) -> impl Iterator<Item = ColumnPos> + '_ {
        self.reads
            .iter()
            .filter(|(_, read)| read.get == GetTurn::Answered)
            .map(|(&column, _)| column)
    }

    pub(crate) fn retain_sections(
        &mut self,
        column: ColumnPos,
        needed: impl Fn(Entity) -> bool,
    ) -> usize {
        self.reads.get_mut(&column).map_or(0, |read| {
            read.sections.retain(|&section| needed(section));
            read.sections.len()
        })
    }

    pub(crate) fn note_landed(&mut self) {
        self.supply.landed_in_pass = self.supply.landed_in_pass.saturating_add(1);
    }

    pub(crate) fn has_open_supply(&self) -> bool {
        !self.is_idle() || self.supply != SupplyTally::default()
    }

    pub(crate) fn close_supply_pass(&mut self) {
        let supply = &mut self.supply;
        supply.passes = supply.passes.saturating_add(1);
        supply.landed = supply.landed.saturating_add(supply.landed_in_pass);
        supply.landed_max = supply.landed_max.max(supply.landed_in_pass);
        supply.landed_in_pass = 0;
        self.send_held_gets();
        let supply = &mut self.supply;
        supply.waiting_max = supply.waiting_max.max(self.held_gets.len());
        if supply.passes < SUPPLY_REPORT_PASSES && !self.is_idle() {
            return;
        }
        let supply = &self.supply;
        if supply.store_answers != 0
            || supply.generated != 0
            || supply.asks != 0
            || supply.landed != 0
            || !self.reads.is_empty()
        {
            tracing::debug!(
                target: "column_supply",
                passes = supply.passes,
                reads = self.reads.len(),
                held_gets = self.held_gets.len(),
                waiting_max = supply.waiting_max,
                arrived_bytes = self.arrived_bytes,
                arrived_bytes_max = supply.arrived_bytes_max,
                budget_bytes = self.arrived_budget.0,
                store_answers = supply.store_answers,
                asks = supply.asks,
                generated = supply.generated,
                landed = supply.landed,
                landed_max = supply.landed_max,
                budget_units = supply.budget_units,
                landed_units = supply.landed_units,
                deferred = self.answers.len(),
                "cell"
            );
        }
        self.supply = SupplyTally::default();
    }

    fn note_answered(&mut self, column: ColumnPos) {
        let Some(gets) = self.gets_by_column.get_mut(&column) else {
            return;
        };
        *gets = gets.saturating_sub(1);
        if *gets == 0 {
            self.gets_by_column.remove(&column);
        }
    }

    fn is_over_budget(&self) -> bool {
        self.arrived_bytes
            .saturating_add(self.gets_in_flight.saturating_mul(self.decoded_bytes.0))
            > self.arrived_budget.0
    }

    fn get_from_store(&mut self, column: ColumnPos) {
        let over_budget = self.is_over_budget();
        let Some(read) = self.reads.get_mut(&column) else {
            return;
        };
        if read.get == GetTurn::Held {
            return;
        }
        if over_budget {
            read.get = GetTurn::Held;
            self.held_gets.push_back(column);
            return;
        }
        read.get = GetTurn::Sent;
        self.send_get(column);
    }

    fn send_get(&mut self, column: ColumnPos) {
        self.sent.push(StoreInput::Get { key: column });
        self.gets_in_flight = self.gets_in_flight.saturating_add(1);
        let gets = self.gets_by_column.entry(column).or_default();
        *gets = gets.saturating_add(1);
        if !self.generates() || self.written_columns.contains_key(&column) {
            return;
        }
        let Some(read) = self.reads.get_mut(&column) else {
            return;
        };
        if read.want.is_some() {
            return;
        }
        let pin = if read.sections.is_empty() {
            GenerationPin::View
        } else {
            GenerationPin::Ticket
        };
        read.want = Some(pin);
        self.generation_asks.push(ColumnWant {
            column,
            pin,
            kind: WantKind::IfMissing,
        });
    }

    fn send_held_gets(&mut self) {
        while !self.is_over_budget() {
            let Some(column) = self.held_gets.pop_front() else {
                return;
            };
            let Some(read) = self.reads.get_mut(&column) else {
                continue;
            };
            if read.get != GetTurn::Held {
                continue;
            }
            read.get = GetTurn::Sent;
            self.send_get(column);
        }
    }

    pub(crate) fn put(&mut self, column: ColumnPos, chunk: StoredColumn) {
        self.written = self.written.next();
        self.written_columns.insert(column, self.written);
        self.written_checks.push(column);
        self.sent.push(StoreInput::Put {
            key: column,
            chunk: VersionedChunk {
                version: self.written,
                chunk,
            },
        });
        if let Some(read) = self.reads.get_mut(&column) {
            read.from = ReadFrom::Store;
            self.get_from_store(column);
        }
    }

    pub(crate) fn check_written(&mut self, column: ColumnPos) {
        if self.written_columns.contains_key(&column) {
            self.written_checks.push(column);
        }
    }

    pub(crate) fn release_written(&mut self, in_use: impl Fn(ColumnPos) -> bool) {
        for column in self.written_checks.drain(..) {
            if !self.reads.contains_key(&column) && !in_use(column) {
                self.written_columns.remove(&column);
            }
        }
    }

    pub(crate) fn put_generated(&mut self, column: ColumnPos, chunk: StoredColumn) {
        if self.last_written(column).is_none() {
            self.put_version(column, ChunkVersion::default(), chunk);
        }
    }

    pub(crate) fn put_waiting_generated(&mut self) {
        self.arrived_bytes = 0;
        for arrived in mem::take(&mut self.answers) {
            if let Answer::Generated(GenerationAnswer {
                column,
                outcome: GenerationOutcome::Generated(chunk),
            }) = arrived.answer
            {
                self.put_generated(column, *chunk);
            }
        }
    }

    pub(crate) fn put_lit(&mut self, column: ColumnPos, version: ChunkVersion, lit: &StoredColumn) {
        if self.generates() {
            self.put_version(column, version, lit.clone());
        }
    }

    fn put_version(&mut self, column: ColumnPos, version: ChunkVersion, chunk: StoredColumn) {
        self.sent.push(StoreInput::Put {
            key: column,
            chunk: VersionedChunk { version, chunk },
        });
    }

    pub(crate) fn refuse(&mut self, column: ColumnPos, sections: Vec<Entity>) {
        if !sections.is_empty() {
            self.refused.insert(column, sections);
        }
    }

    pub(crate) fn refuses(&mut self, column: ColumnPos, section: Entity) -> bool {
        let Some(held) = self.refused.get_mut(&column) else {
            return false;
        };
        if !held.contains(&section) {
            held.push(section);
        }
        true
    }

    #[must_use]
    pub fn can_land(&self, column: ColumnPos) -> bool {
        !self.is_refused(column) && !self.is_unreadable(column)
    }

    pub fn is_refused(&self, column: ColumnPos) -> bool {
        self.refused.contains_key(&column)
    }

    pub(crate) fn is_unreadable(&self, column: ColumnPos) -> bool {
        self.reads
            .get(&column)
            .is_some_and(|read| read.saved != SavedColumn::Unknown)
    }

    pub(crate) fn release_refused(&mut self, column: ColumnPos, section: Entity) -> bool {
        let Some(held) = self.refused.get_mut(&column) else {
            return false;
        };
        held.retain(|&kept| kept != section);
        held.is_empty() && self.refused.remove(&column).is_some()
    }

    pub(crate) fn take(&mut self, column: ColumnPos, section: Entity) {
        match self.reads.entry(column) {
            Entry::Vacant(vacant) => {
                vacant.insert(ColumnRead::new()).sections.push(section);
                self.get_from_store(column);
            }
            Entry::Occupied(occupied) => {
                let read = occupied.into_mut();
                read.sections.push(section);
                if read.want == Some(GenerationPin::View) {
                    read.want = Some(GenerationPin::Ticket);
                    self.generation_asks.push(ColumnWant {
                        column,
                        pin: GenerationPin::Ticket,
                        kind: WantKind::PinRaise,
                    });
                }
            }
        }
    }

    pub(crate) fn fetch(&mut self, column: ColumnPos) {
        if let Entry::Vacant(vacant) = self.reads.entry(column) {
            vacant.insert(ColumnRead::new());
            self.get_from_store(column);
        }
    }

    pub(crate) fn view(&mut self, column: ColumnPos, stored: StoredColumn, delivery: Delivery) {
        self.viewed.push(ViewedColumn {
            column,
            stored,
            delivery,
        });
    }

    #[must_use]
    pub fn has_viewed(&self) -> bool {
        !self.viewed.is_empty()
    }

    pub fn take_viewed(&mut self) -> vec::Drain<'_, ViewedColumn> {
        self.viewed.drain(..)
    }

    pub(crate) fn next_fetched(&mut self) -> Option<FetchedColumn> {
        self.fetched.pop_front()
    }

    pub(crate) fn take_read(&mut self, column: ColumnPos) -> Option<ColumnRead> {
        let read = self.reads.remove(&column)?;
        self.check_written(column);
        Some(read)
    }

    pub(crate) fn push_fetched(
        &mut self,
        column: ColumnPos,
        found: Result<VersionedChunk<StoredColumn>, NoColumn>,
    ) {
        self.fetched.push_back(FetchedColumn { column, found });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bevy_ecs::entity::Entity;
    use mcrs_minecraft_chunk::{ChunkBlocks, VoxelPalette};
    use mcrs_voxel::BlockStateId;

    use crate::stored_columns_landing::tests::empty_column;

    #[test]
    fn a_column_never_written_here_sends_its_get_with_a_want_for_a_missing_answer() {
        let mut link = ColumnStoreLink::default();
        link.generate_through_world();
        let column = ColumnPos::new(3, 4);
        link.take(column, Entity::PLACEHOLDER);

        let mut asks = Vec::new();
        link.take_generation_asks(&mut asks);
        assert_eq!(
            asks,
            [ColumnWant {
                column,
                pin: GenerationPin::Ticket,
                kind: WantKind::IfMissing,
            }],
            "the want leaves with the Get and applies only to a missing answer"
        );
        assert!(
            matches!(link.sent.as_slice(), [StoreInput::Get { key }] if *key == column),
            "the data layer is asked in the same tick"
        );

        asks.clear();
        let written = ColumnPos::new(5, 6);
        link.put(written, empty_column());
        link.take(written, Entity::PLACEHOLDER);
        link.take_generation_asks(&mut asks);
        assert!(asks.is_empty(), "a column written here is never generated");
    }

    #[test]
    fn a_section_that_joins_a_view_read_in_generation_pins_the_column_by_its_ticket() {
        let column = ColumnPos::new(3, 4);
        let mut link = ColumnStoreLink::default();
        link.generate_through_world();
        link.fetch(column);
        let mut asks = Vec::new();
        link.take_generation_asks(&mut asks);
        assert_eq!(
            asks,
            [ColumnWant {
                column,
                pin: GenerationPin::View,
                kind: WantKind::IfMissing,
            }],
            "a view read wants the column pinned by the view"
        );

        asks.clear();
        link.take(column, Entity::PLACEHOLDER);
        link.take(column, Entity::PLACEHOLDER);
        link.take_generation_asks(&mut asks);
        assert_eq!(
            asks,
            [ColumnWant {
                column,
                pin: GenerationPin::Ticket,
                kind: WantKind::PinRaise,
            }],
            "the first section raises the pin once"
        );
    }

    pub(crate) fn bytes_of(column: &StoredColumn) -> usize {
        column_bytes(column)
    }

    fn gets(link: &mut ColumnStoreLink) -> Vec<ColumnPos> {
        let mut sent = Vec::new();
        link.take_sent(&mut sent);
        sent.into_iter()
            .filter_map(|input| match input {
                StoreInput::Get { key } => Some(key),
                _ => None,
            })
            .collect()
    }

    fn drain_arrived(link: &mut ColumnStoreLink) {
        let mut arrived = Vec::new();
        link.take_landing(u64::MAX, &[], &mut arrived);
        link.close_supply_pass();
    }

    #[test]
    fn a_late_store_never_holds_more_reads_than_the_budget_lets_arrive_at_once() {
        const COLUMNS: i32 = 40;
        let stone = BlockStateId::checked(1, usize::MAX).unwrap();
        let mut cells = vec![BlockStateId::AIR; mcrs_voxel::LocalPos::COUNT];
        cells[0] = stone;
        let mut stored = empty_column();
        stored.sections = (0..24)
            .map(|_| {
                StoredSection::new(
                    ChunkBlocks::new(VoxelPalette::from_cells(&cells).unwrap()),
                    VoxelPalette::default(),
                    None,
                    None,
                )
            })
            .collect();
        let bytes = bytes_of(&stored);
        let budget = 8 * bytes;
        let mut link = ColumnStoreLink::default().with_arrived_budget(budget);
        for x in 0..COLUMNS {
            link.take(ColumnPos::new(x, 0), Entity::PLACEHOLDER);
        }

        let mut read = Vec::new();
        while !link.reads.is_empty() {
            let sent = gets(&mut link);
            assert!(!sent.is_empty(), "the held Gets stop after {read:?}");
            assert!(
                sent.len() * bytes <= budget + bytes,
                "{} reads of {bytes} bytes are in flight over a budget of {budget}",
                sent.len()
            );
            link.receive(
                sent.iter()
                    .map(|&key| StoreOutput::Found {
                        key,
                        chunk: VersionedChunk {
                            version: ChunkVersion::default(),
                            chunk: stored.clone(),
                        },
                    })
                    .collect(),
            );
            assert!(link.arrived_bytes() <= budget + bytes);
            for &column in &sent {
                link.note_answered(column);
                link.take_read(column);
            }
            read.extend(sent);
            drain_arrived(&mut link);
        }
        assert_eq!(
            read,
            (0..COLUMNS)
                .map(|x| ColumnPos::new(x, 0))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn arrived_columns_over_the_budget_hold_new_gets_until_they_are_drained() {
        let [first, second, third, fourth] = [0, 1, 2, 3].map(|x| ColumnPos::new(x, 0));
        let mut link = ColumnStoreLink::default().with_arrived_budget(0);
        link.take(first, Entity::PLACEHOLDER);
        assert_eq!(gets(&mut link), [first]);

        link.receive(vec![StoreOutput::Missing { key: first }]);
        link.take(second, Entity::PLACEHOLDER);
        assert_eq!(gets(&mut link), [second], "a missing answer has no bytes");
        link.receive(vec![StoreOutput::Missing { key: second }]);

        link.receive_generated(vec![GenerationAnswer {
            column: second,
            outcome: GenerationOutcome::Generated(Box::new(empty_column())),
        }]);
        link.take(third, Entity::PLACEHOLDER);
        link.fetch(fourth);
        assert!(
            gets(&mut link).is_empty(),
            "a generated column waits for landing with its bytes"
        );

        drain_arrived(&mut link);
        assert_eq!(link.arrived_bytes(), 0);
        for held in [third, fourth] {
            assert_eq!(
                gets(&mut link),
                [held],
                "the drained bytes free the held Gets in their order, one read at a time"
            );
            link.receive(vec![StoreOutput::Missing { key: held }]);
            drain_arrived(&mut link);
        }
    }
}
