use std::collections::VecDeque;
use std::collections::hash_map::Entry;
use std::vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Resource;
use mcrs_engine_store::{ChunkVersion, StoreInput, StoreOutput, VersionedChunk};
use mcrs_minecraft_engine_column_lifecycle as column_lifecycle;
use mcrs_minecraft_engine_column_lifecycle::OwnedColumns;
use mcrs_voxel::ColumnPos;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::column_asks::{
    ColumnAnswer, ColumnAsk, ColumnHold, ColumnOrigin, Hold, OtherColumns, OwnerReply,
};
use crate::column_generation::{
    GenerationAnswer, GenerationOutcome, GenerationPin, GenerationWant,
};
use mcrs_minecraft_region_disk::stored_column::StoredColumn;

pub type ColumnStoreInput = StoreInput<ColumnPos, StoredColumn>;

pub type ColumnStoreOutput = StoreOutput<ColumnPos, StoredColumn>;

impl From<GenerationAnswer> for ColumnStoreOutput {
    fn from(answer: GenerationAnswer) -> Self {
        let key = answer.column;
        match answer.outcome {
            GenerationOutcome::Generated(chunk) => StoreOutput::Found {
                key,
                chunk: VersionedChunk {
                    version: ChunkVersion::default(),
                    chunk: *chunk,
                },
            },
            GenerationOutcome::Missing => StoreOutput::Missing { key },
            GenerationOutcome::Failed => StoreOutput::Failed { key },
        }
    }
}

pub(crate) const GET_WINDOW: usize = 64;

#[derive(Resource, Default)]
pub struct ColumnStoreLink {
    owned: Option<OwnedColumns>,
    sent: Vec<ColumnStoreInput>,
    answers: Vec<ColumnStoreOutput>,
    written: ChunkVersion,
    pub(crate) reads: FxHashMap<ColumnPos, ColumnRead>,
    pub(crate) viewed: Vec<ViewedColumn>,
    pub(crate) fetched: VecDeque<FetchedColumn>,
    written_columns: FxHashMap<ColumnPos, ChunkVersion>,
    others: OtherColumns,
    asked: Vec<ColumnAsk>,
    out_asks: Vec<ColumnAsk>,
    out_answers: Vec<ColumnAnswer>,
    out_holds: Vec<ColumnHold>,
    generation: Generation,
    generation_asks: Vec<GenerationWant>,
    provisional: FxHashSet<ColumnPos>,
    interest_checks: Vec<ColumnPos>,
    refused: FxHashMap<ColumnPos, Vec<Entity>>,
    written_checks: Vec<ColumnPos>,
    waiting_gets: VecDeque<ColumnPos>,
    gets_by_column: FxHashMap<ColumnPos, u32>,
    gets_in_flight: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Generation {
    #[default]
    Off,
    World,
}

pub(crate) struct ColumnRead {
    pub(crate) sections: Vec<Entity>,
    pub(crate) produced: Produced,
    pub(crate) at_least: ChunkVersion,
    pub(crate) from: ReadFrom,
    get: GetTurn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GetTurn {
    Sent,
    Waiting,
}

impl ColumnRead {
    fn new() -> Self {
        Self {
            sections: Vec::new(),
            produced: Produced::No,
            at_least: ChunkVersion::default(),
            from: ReadFrom::Store,
            get: GetTurn::Sent,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadFrom {
    Store,
    Generation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Produced {
    No,
    Yes,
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
    pub(crate) answer: FetchedAnswer,
}

pub(crate) enum FetchedAnswer {
    Stored(VersionedChunk<StoredColumn>),
    Generated(StoredColumn),
    Unheld,
}

impl ColumnStoreLink {
    #[must_use]
    pub fn new(owned: Option<OwnedColumns>) -> Self {
        Self {
            owned,
            ..Self::default()
        }
    }

    pub fn generate_through_world(&mut self) {
        self.generation = Generation::World;
    }

    #[must_use]
    pub fn generates(&self) -> bool {
        self.generation == Generation::World
    }

    pub fn take_generation_asks(&mut self, out: &mut Vec<GenerationWant>) {
        out.append(&mut self.generation_asks);
    }

    pub(crate) fn read_generated(&mut self, column: ColumnPos) -> bool {
        if !self.generates() {
            return false;
        }
        let Some(read) = self.reads.get_mut(&column) else {
            return false;
        };
        read.from = ReadFrom::Generation;
        let pin = if read.sections.is_empty() {
            GenerationPin::View
        } else {
            GenerationPin::Ticket
        };
        self.generation_asks.push(GenerationWant { column, pin });
        true
    }

    pub(crate) fn origin(&self, column: ColumnPos) -> ColumnOrigin {
        if !column_lifecycle::owns(self.owned.as_ref(), column) {
            return self.others.origin(column);
        }
        if self.written_columns.contains_key(&column) {
            ColumnOrigin::DataLayer
        } else {
            ColumnOrigin::Generation
        }
    }

    pub fn is_idle(&self) -> bool {
        self.sent.is_empty()
            && self.answers.is_empty()
            && self.reads.is_empty()
            && self.viewed.is_empty()
            && self.fetched.is_empty()
            && self.asked.is_empty()
            && self.out_asks.is_empty()
            && self.out_answers.is_empty()
            && self.out_holds.is_empty()
            && self.generation_asks.is_empty()
            && self.interest_checks.is_empty()
            && self.written_checks.is_empty()
    }

    pub(crate) fn report(&mut self, hold: ColumnHold) {
        if self
            .owned
            .is_some_and(|owned| owned.is_read_by_others(hold.column))
        {
            self.out_holds.push(hold);
        }
    }

    pub fn note_hold(&mut self, hold: ColumnHold) {
        self.others.note(hold);
    }

    pub fn receive_ask(&mut self, ask: ColumnAsk) {
        self.asked.push(ask);
    }

    pub(crate) fn has_asks(&self) -> bool {
        !self.asked.is_empty()
    }

    pub(crate) fn answer_asks(&mut self, mut reply: impl FnMut(ColumnPos) -> Option<OwnerReply>) {
        let out = &mut self.out_answers;
        self.asked.retain(|ask| match reply(ask.column) {
            Some(reply) => {
                out.push(ColumnAnswer {
                    to: ask.from,
                    column: ask.column,
                    reply,
                });
                false
            }
            None => true,
        });
    }

    pub fn receive_answer(&mut self, answer: ColumnAnswer) {
        let key = answer.column;
        match answer.reply {
            OwnerReply::Snapshot(chunk) => self.answers.push(StoreOutput::Found {
                key,
                chunk: VersionedChunk {
                    version: ChunkVersion::default(),
                    chunk: *chunk,
                },
            }),
            OwnerReply::NotHeld => self.get_from_store(key),
        }
    }

    pub fn take_mail(&mut self, mail: &mut ColumnStoreMail) {
        mail.asks.append(&mut self.out_asks);
        mail.answers.append(&mut self.out_answers);
        mail.holds.append(&mut self.out_holds);
    }

    pub(crate) fn last_written(&self, column: ColumnPos) -> Option<ChunkVersion> {
        self.written_columns.get(&column).copied()
    }

    pub fn take_sent(&mut self, out: &mut Vec<ColumnStoreInput>) {
        out.append(&mut self.sent);
    }

    pub fn receive(&mut self, answers: Vec<ColumnStoreOutput>) {
        for answer in &answers {
            let (StoreOutput::Found { key, .. }
            | StoreOutput::Provisional { key, .. }
            | StoreOutput::Missing { key }
            | StoreOutput::Unreadable { key }
            | StoreOutput::Failed { key }) = answer;
            self.note_answered(*key);
        }
        self.answers.extend(answers);
        self.send_waiting_gets();
    }

    pub fn receive_generated(&mut self, answers: Vec<ColumnStoreOutput>) {
        self.answers.extend(answers);
    }

    fn note_answered(&mut self, column: ColumnPos) {
        let Some(gets) = self.gets_by_column.get_mut(&column) else {
            return;
        };
        *gets = gets.saturating_sub(1);
        if *gets == 0 {
            self.gets_by_column.remove(&column);
        }
        self.gets_in_flight = self.gets_in_flight.saturating_sub(1);
    }

    fn get_from_store(&mut self, column: ColumnPos) {
        if self
            .reads
            .get(&column)
            .is_some_and(|read| read.get == GetTurn::Waiting)
        {
            return;
        }
        let turn = if self.gets_in_flight < GET_WINDOW {
            self.send_get(column);
            GetTurn::Sent
        } else {
            self.waiting_gets.push_back(column);
            GetTurn::Waiting
        };
        if let Some(read) = self.reads.get_mut(&column) {
            read.get = turn;
        }
    }

    fn send_get(&mut self, column: ColumnPos) {
        self.sent.push(StoreInput::Get { key: column });
        let gets = self.gets_by_column.entry(column).or_default();
        *gets = gets.saturating_add(1);
        self.gets_in_flight = self.gets_in_flight.saturating_add(1);
    }

    fn send_waiting_gets(&mut self) {
        while self.gets_in_flight < GET_WINDOW {
            let Some(column) = self.waiting_gets.pop_front() else {
                return;
            };
            let Some(read) = self.reads.get_mut(&column) else {
                continue;
            };
            if read.get != GetTurn::Waiting {
                continue;
            }
            read.get = GetTurn::Sent;
            self.send_get(column);
        }
    }

    pub(crate) fn put(&mut self, column: ColumnPos, chunk: StoredColumn) {
        self.written = self.written.next();
        self.written_columns.insert(column, self.written);
        if self.generates() {
            self.written_checks.push(column);
        }
        self.report(ColumnHold {
            column,
            hold: Hold::Written,
        });
        self.sent.push(StoreInput::Put {
            key: column,
            chunk: VersionedChunk {
                version: self.written,
                chunk,
            },
        });
        if let Some(read) = self.reads.get_mut(&column) {
            read.at_least = self.written;
            read.from = ReadFrom::Store;
            self.get_from_store(column);
        }
    }

    pub(crate) fn keep_provisional(&mut self, column: ColumnPos, chunk: StoredColumn) {
        self.sent
            .push(StoreInput::PutProvisional { key: column, chunk });
        self.hold_provisional(column);
    }

    pub(crate) fn hold_provisional(&mut self, column: ColumnPos) {
        if !self.provisional.insert(column) {
            self.sent.push(StoreInput::Release { key: column });
        }
        self.interest_checks.push(column);
    }

    pub(crate) fn check_interest(&mut self, column: ColumnPos) {
        if self.provisional.contains(&column) {
            self.interest_checks.push(column);
        }
        self.check_written(column);
    }

    pub(crate) fn check_written(&mut self, column: ColumnPos) {
        if self.generates() && self.written_columns.contains_key(&column) {
            self.written_checks.push(column);
        }
    }

    pub(crate) fn release_provisional(&mut self, in_interest: impl Fn(ColumnPos) -> bool) {
        for column in self.interest_checks.drain(..) {
            if !self.reads.contains_key(&column)
                && !in_interest(column)
                && self.provisional.remove(&column)
            {
                self.sent.push(StoreInput::Release { key: column });
            }
        }
    }

    pub(crate) fn release_written(&mut self, in_use: impl Fn(ColumnPos) -> bool) {
        for column in self.written_checks.drain(..) {
            if !self.reads.contains_key(&column) && !in_use(column) {
                self.written_columns.remove(&column);
            }
        }
    }

    pub(crate) fn put_lit(&mut self, column: ColumnPos, chunk: VersionedChunk<StoredColumn>) {
        if column_lifecycle::owns(self.owned.as_ref(), column) {
            self.sent.push(StoreInput::Put { key: column, chunk });
        }
    }

    pub(crate) fn settle(&mut self, column: ColumnPos, chunk: StoredColumn) {
        self.sent.push(StoreInput::Settle { key: column, chunk });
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

    pub fn is_refused(&self, column: ColumnPos) -> bool {
        self.refused.contains_key(&column)
    }

    pub(crate) fn release_refused(&mut self, column: ColumnPos, section: Entity) {
        let Some(held) = self.refused.get_mut(&column) else {
            return;
        };
        held.retain(|&kept| kept != section);
        if held.is_empty() {
            self.refused.remove(&column);
        }
    }

    fn read(&mut self, column: ColumnPos) -> &mut ColumnRead {
        if let Entry::Vacant(vacant) = self.reads.entry(column) {
            vacant.insert(ColumnRead::new());
            if let (Some(owned), ColumnOrigin::Owner) = (self.owned, self.origin(column)) {
                self.out_asks.push(ColumnAsk {
                    from: owned.index(),
                    column,
                });
            } else {
                self.get_from_store(column);
            }
        }
        self.reads.entry(column).or_insert_with(ColumnRead::new)
    }

    pub(crate) fn take(&mut self, column: ColumnPos, section: Entity) {
        let read = self.read(column);
        let pins = read.from == ReadFrom::Generation && read.sections.is_empty();
        read.sections.push(section);
        if pins {
            self.generation_asks.push(GenerationWant {
                column,
                pin: GenerationPin::Ticket,
            });
        }
    }

    pub(crate) fn fetch(&mut self, column: ColumnPos) {
        self.read(column).produced = Produced::Yes;
    }

    pub(crate) fn outputs(&mut self) -> vec::Drain<'_, ColumnStoreOutput> {
        self.answers.drain(..)
    }

    pub(crate) fn view(&mut self, column: ColumnPos, stored: StoredColumn, delivery: Delivery) {
        self.viewed.push(ViewedColumn {
            column,
            stored,
            delivery,
        });
    }

    pub fn take_viewed(&mut self) -> vec::Drain<'_, ViewedColumn> {
        self.viewed.drain(..)
    }

    pub(crate) fn next_fetched(&mut self) -> Option<FetchedColumn> {
        self.fetched.pop_front()
    }

    pub(crate) fn read_of(&self, column: ColumnPos) -> Option<&ColumnRead> {
        self.reads.get(&column)
    }

    pub(crate) fn take_read(&mut self, column: ColumnPos) -> Option<ColumnRead> {
        self.reads.remove(&column)
    }

    pub(crate) fn push_fetched(&mut self, column: ColumnPos, answer: FetchedAnswer) {
        self.fetched.push_back(FetchedColumn { column, answer });
    }
}

#[derive(Debug, Default)]
pub struct ColumnStoreMail {
    pub holds: Vec<ColumnHold>,
    pub asks: Vec<ColumnAsk>,
    pub answers: Vec<ColumnAnswer>,
}

impl ColumnStoreMail {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.holds.is_empty() && self.asks.is_empty() && self.answers.is_empty()
    }

    pub fn append(&mut self, other: &mut Self) {
        self.holds.append(&mut other.holds);
        self.asks.append(&mut other.asks);
        self.answers.append(&mut other.answers);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::entity::Entity;
    use core::num::NonZeroU32;
    use mcrs_engine_cell::CellIndex;
    use mcrs_minecraft_engine_column_lifecycle::region_partition;
    use mcrs_minecraft_engine_session::ChunkTrackingView;

    use crate::column_production::ColumnProduction;
    use crate::stored_columns_landing::tests::empty_column;
    use mcrs_voxel::SectionPos;

    #[test]
    fn a_column_never_written_here_asks_the_disk_before_the_world_generator() {
        let mut link = ColumnStoreLink::new(None);
        link.generate_through_world();
        let column = ColumnPos::new(3, 4);
        link.take(column, Entity::PLACEHOLDER);

        let mut asks = Vec::new();
        link.take_generation_asks(&mut asks);
        assert!(asks.is_empty(), "the generator waits for a missing answer");
        assert!(
            matches!(link.sent.first(), Some(StoreInput::Get { key }) if *key == column),
            "the data layer is asked first"
        );

        link.sent.clear();
        link.receive_answer(ColumnAnswer {
            to: CellIndex(0),
            column,
            reply: OwnerReply::NotHeld,
        });
        link.take_generation_asks(&mut asks);
        assert!(
            asks.is_empty(),
            "an owner that lets the column go does not send it to the generator"
        );
        assert!(
            matches!(link.sent.as_slice(), [StoreInput::Get { key }] if *key == column),
            "an owner that lets the column go sends the read to the data layer"
        );
    }

    fn releases(link: &mut ColumnStoreLink) -> Vec<ColumnPos> {
        let mut sent = Vec::new();
        link.take_sent(&mut sent);
        sent.into_iter()
            .filter_map(|input| match input {
                StoreInput::Release { key } => Some(key),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_cell_holds_a_provisional_column_once_and_releases_it_when_its_interest_ends() {
        let column = ColumnPos::new(3, 4);
        let far = ColumnPos::new(9, 9);
        let mut link = ColumnStoreLink::new(None);
        link.hold_provisional(column);
        link.hold_provisional(far);
        assert!(releases(&mut link).is_empty());
        link.hold_provisional(column);
        assert_eq!(releases(&mut link), [column], "a second hold is given back");

        link.release_provisional(|_| true);
        assert!(releases(&mut link).is_empty());
        assert!(link.is_idle());

        link.take(far, Entity::PLACEHOLDER);
        link.check_interest(column);
        link.check_interest(far);
        link.release_provisional(|_| false);
        assert_eq!(
            releases(&mut link),
            [column],
            "a waiting read keeps its column"
        );

        link.reads.clear();
        link.check_interest(far);
        link.release_provisional(|_| false);
        assert_eq!(releases(&mut link), [far]);
        link.check_interest(far);
        link.release_provisional(|_| false);
        assert!(releases(&mut link).is_empty(), "a column is released once");
    }

    #[test]
    fn a_view_that_moves_releases_the_provisional_columns_that_it_left() {
        let left = ColumnPos::new(3, 0);
        let reached = ColumnPos::new(8, 0);
        let mut link = ColumnStoreLink::new(None);
        link.hold_provisional(left);
        link.hold_provisional(reached);
        link.release_provisional(|_| true);
        let mut production = ColumnProduction::default();
        for x in [0, 10] {
            let mut views = vec![ChunkTrackingView::new(SectionPos::new(x, 0, 0), 2, 2)];
            production.screen(&mut views, None, &mut link);
        }

        link.release_provisional(|column| production.is_viewed(column));
        assert_eq!(releases(&mut link), [left]);
    }

    #[test]
    fn a_section_that_joins_a_view_read_in_generation_pins_the_column_by_its_ticket() {
        let column = ColumnPos::new(3, 4);
        let mut link = ColumnStoreLink::new(None);
        link.generate_through_world();
        link.fetch(column);
        assert!(
            link.read_generated(column),
            "the view read goes to generation"
        );
        let mut asks = Vec::new();
        link.take_generation_asks(&mut asks);
        assert_eq!(
            asks,
            [GenerationWant {
                column,
                pin: GenerationPin::View
            }]
        );

        asks.clear();
        link.take(column, Entity::PLACEHOLDER);
        link.take(column, Entity::PLACEHOLDER);
        link.take_generation_asks(&mut asks);
        assert_eq!(
            asks,
            [GenerationWant {
                column,
                pin: GenerationPin::Ticket
            }],
            "the first section raises the pin once"
        );
    }

    #[test]
    fn a_generated_answer_frees_no_disk_read_slot() {
        let mut link = ColumnStoreLink::new(None);
        let columns: Vec<ColumnPos> = (0..=i32::try_from(GET_WINDOW).expect("a small window"))
            .map(|x| ColumnPos::new(x, 0))
            .collect();
        for &column in &columns {
            link.take(column, Entity::PLACEHOLDER);
        }
        let mut sent = Vec::new();
        link.take_sent(&mut sent);
        assert_eq!(sent.len(), GET_WINDOW, "the last read waits for a slot");

        link.receive_generated(vec![StoreOutput::Missing { key: columns[0] }]);
        sent.clear();
        link.take_sent(&mut sent);
        assert!(
            sent.is_empty(),
            "the disk read of the column is still in flight"
        );

        link.receive(vec![StoreOutput::Missing { key: columns[0] }]);
        link.take_sent(&mut sent);
        assert!(
            matches!(sent.as_slice(), [StoreInput::Get { key }] if Some(key) == columns.last()),
            "the disk answer frees the slot for the waiting read"
        );
    }

    #[test]
    fn only_the_owner_writes_a_relit_column_back() {
        let column = ColumnPos::new(0, 0);
        let partition = region_partition(NonZeroU32::new(2).expect("two cells"));
        for index in 0..2 {
            let owned = OwnedColumns::new(partition, CellIndex(index));
            let mut link = ColumnStoreLink::new(Some(owned));
            link.put_lit(
                column,
                VersionedChunk {
                    version: ChunkVersion::default(),
                    chunk: empty_column(),
                },
            );
            let mut sent = Vec::new();
            link.take_sent(&mut sent);
            let put = matches!(sent.as_slice(), [StoreInput::Put { key, .. }] if *key == column);
            assert_eq!(
                put,
                owned.owns(column),
                "cell {index} owns {}",
                owned.owns(column)
            );
        }
    }
}
