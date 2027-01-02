use std::collections::VecDeque;
use std::{iter, mem};

use mcrs_engine_link::{Stage, Step, TaskId, TaskOutcome};
use rustc_hash::{FxHashMap, FxHashSet};
use tracing::error;

use crate::backing::Backing;
use crate::disk_store::{
    BatchRecord, DecodeEnd, DiskRead, DiskStore, EncodeEnd, Encoding, ForceOutcome, Reading,
    RecordDecision, RecordSize, StoreTask,
};
use crate::store_messages::{StoreInput, StoreOutput};
use crate::versioned_chunk::{ChunkVersion, VersionedChunk};
use crate::write_order::{Attempt, Dirty, EncodeState, WriteOrder, WritePlace};

const ENCODES_AHEAD: usize = 32;
const BATCH_RECORDS: usize = 32;
const SCAN_ENTRIES: usize = 256;
const BATCH_BYTES: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StageOutput<K, C> {
    Answer(StoreOutput<K, C>),
    Flushed { ok: bool },
}

struct PendingFlush {
    before: WritePlace,
    ok: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StepWork {
    Force,
    RecordWrite,
}

type ReadResult<D> = Result<DiskRead<<D as DiskStore>::Chunk>, <D as DiskStore>::Error>;

type EncodeResult<D> = Result<<D as DiskStore>::Encoded, <D as DiskStore>::Error>;

pub(crate) struct StoreStage<D: DiskStore> {
    backing: Backing<D>,
    inputs: VecDeque<StoreInput<D::Key, D::Chunk>>,
    dirty: FxHashMap<D::Key, Dirty<D::Chunk, D::Encoded>>,
    written: FxHashSet<D::Key>,
    held: FxHashMap<D::Region, Vec<D::Key>>,
    spare_keys: Vec<Vec<D::Key>>,
    order: WriteOrder<D::Key>,
    batch: Vec<D::Key>,
    flushes: VecDeque<PendingFlush>,
    encoding: FxHashMap<TaskId, D::Key>,
    decoding: FxHashMap<TaskId, D::Key>,
    open_gets: FxHashMap<D::Key, usize>,
    read_answers: Vec<StoreOutput<D::Key, D::Chunk>>,
    work_left: bool,
}

impl<D: DiskStore> StoreStage<D> {
    pub(crate) fn new(backing: Backing<D>) -> Self {
        Self {
            backing,
            inputs: VecDeque::new(),
            dirty: FxHashMap::default(),
            written: FxHashSet::default(),
            held: FxHashMap::default(),
            spare_keys: Vec::new(),
            order: WriteOrder::new(),
            batch: Vec::with_capacity(BATCH_RECORDS),
            flushes: VecDeque::new(),
            encoding: FxHashMap::default(),
            decoding: FxHashMap::default(),
            open_gets: FxHashMap::default(),
            read_answers: Vec::new(),
            work_left: false,
        }
    }

    fn put(&mut self, key: D::Key, chunk: VersionedChunk<D::Chunk>) {
        if chunk.version == ChunkVersion::default() {
            if self.written.contains(&key) {
                return;
            }
        } else {
            self.written.insert(key);
        }
        if let Some(keys) = self.held.remove(&D::region_of(key)) {
            self.requeue(keys);
        }
        if let Some(dirty) = self.dirty.get_mut(&key) {
            if dirty.chunk.version <= chunk.version {
                dirty.chunk = chunk;
                dirty.encode = EncodeState::Due;
            } else if self.backing.writer().is_some() {
                error!(
                    kept = dirty.chunk.version.0,
                    dropped = chunk.version.0,
                    "the store dropped a write with a lower version than the unwritten one"
                );
            }
            return;
        }
        self.keep(key, chunk);
    }

    fn keep(&mut self, key: D::Key, chunk: VersionedChunk<D::Chunk>) {
        let place = match self.backing {
            Backing::ReadWrite(_) => self.order.push(key),
            Backing::None | Backing::ReadOnly(_) => self.order.next_place,
        };
        self.dirty.insert(key, Dirty::new(chunk, place));
    }

    fn requeue(&mut self, mut keys: Vec<D::Key>) {
        for key in keys.drain(..) {
            if let Some(dirty) = self.dirty.get_mut(&key) {
                dirty.place = self.order.push(key);
                dirty.encode = EncodeState::Due;
            }
        }
        self.spare_keys.push(keys);
    }

    fn request_flush(&mut self) {
        if let Some(disk) = self.backing.writer() {
            disk.begin_flush();
        }
        let held = mem::take(&mut self.held);
        for (_, keys) in held {
            self.requeue(keys);
        }
        self.flushes.push_back(PendingFlush {
            before: self.order.next_place,
            ok: true,
        });
    }

    fn get(&mut self, key: D::Key, step: &mut Step<'_, Self>) {
        if let Some(answer) = self.unwritten(key) {
            step.emit(StageOutput::Answer(answer));
            return;
        }
        if let Some(gets) = self.open_gets.get_mut(&key) {
            *gets = gets.saturating_add(1);
            return;
        }
        let Some(disk) = self.backing.reader() else {
            step.emit(StageOutput::Answer(StoreOutput::Missing { key }));
            return;
        };
        let mut started = None;
        let reading = disk.read(key, || {
            let end = step.begin_task();
            started = Some(end.id());
            DecodeEnd::new(end)
        });
        let answer = match (reading, started) {
            (Reading::Done(read), _) => self.answer(key, read),
            (Reading::Started, Some(id)) => {
                self.decoding.insert(id, key);
                self.open_gets.insert(key, 1);
                return;
            }
            (Reading::Started, None) => {
                error!(?key, "the disk store started no decode of a chunk");
                StoreOutput::Unreadable { key }
            }
        };
        step.emit(StageOutput::Answer(answer));
    }

    fn unwritten(&self, key: D::Key) -> Option<StoreOutput<D::Key, D::Chunk>> {
        let chunk = self.dirty.get(&key)?.chunk.clone();
        Some(StoreOutput::Found { key, chunk })
    }

    fn decoded(&mut self, key: D::Key, outcome: TaskOutcome<StoreTask<D>>) {
        let answer = if let TaskOutcome::Finished {
            output: StoreTask::Decoded(decoded),
            ..
        } = outcome
        {
            let read = self
                .backing
                .reader()
                .map_or(Ok(DiskRead::Missing), |disk| disk.finish_read(key, decoded));
            self.answer(key, read)
        } else {
            error!(?key, "a decode ended without its chunk");
            self.unwritten(key)
                .unwrap_or(StoreOutput::Unreadable { key })
        };
        if let Some(gets) = self.open_gets.remove(&key) {
            self.read_answers.extend(iter::repeat_n(answer, gets));
        }
    }

    fn answer(&mut self, key: D::Key, read: ReadResult<D>) -> StoreOutput<D::Key, D::Chunk> {
        if let Err(err) = &read {
            error!(?key, %err, "the disk store did not read a chunk");
        }
        if let Some(answer) = self.unwritten(key) {
            return answer;
        }
        match read {
            Ok(DiskRead::Found(chunk)) => StoreOutput::Found { key, chunk },
            Ok(DiskRead::Recovered(chunk)) => {
                if self.backing.writer().is_some() {
                    self.keep(key, chunk.clone());
                }
                StoreOutput::Found { key, chunk }
            }
            Ok(DiskRead::Missing) => StoreOutput::Missing { key },
            Err(_) => StoreOutput::Unreadable { key },
        }
    }

    fn start_encodes(&mut self, step: &mut Step<'_, Self>) {
        let mut scanned = 0;
        let mut index = 0;
        while scanned < SCAN_ENTRIES && self.encoding.len() < ENCODES_AHEAD {
            let Some(queued) = self.order.queue.get(index) else {
                return;
            };
            index += 1;
            let key = queued.key;
            let Some(dirty) = WriteOrder::current(&self.dirty, queued) else {
                continue;
            };
            if !matches!(dirty.encode, EncodeState::Due) || self.open_gets.contains_key(&key) {
                scanned += 1;
                continue;
            }
            let Some(disk) = self.backing.writer() else {
                return;
            };
            if disk.record_decision(key, &dirty.chunk) == RecordDecision::Skip {
                self.dirty.remove(&key);
                continue;
            }
            scanned += 1;
            self.start_encode(key, step);
        }
    }

    fn start_encode(&mut self, key: D::Key, step: &mut Step<'_, Self>) {
        let Some(dirty) = self.dirty.get_mut(&key) else {
            return;
        };
        let Some(disk) = self.backing.writer() else {
            return;
        };
        let mut started = None;
        let encoding = disk.encode(key, &dirty.chunk.chunk, || {
            let end = step.begin_task();
            started = Some(end.id());
            EncodeEnd::new(end)
        });
        match (encoding, started) {
            (Encoding::Done(result), _) => self.encoded(key, result),
            (Encoding::Started, Some(id)) => {
                dirty.encode = EncodeState::Running(id);
                self.encoding.insert(id, key);
            }
            (Encoding::Started, None) => {
                error!(
                    "the disk store started no encode, its chunk stays unwritten until a flush or a new write in its region"
                );
                self.hold(key);
            }
        }
    }

    fn encoded(&mut self, key: D::Key, result: EncodeResult<D>) {
        let Some(dirty) = self.dirty.get_mut(&key) else {
            return;
        };
        match result {
            Ok(encoded) => dirty.encode = EncodeState::Ready(encoded),
            Err(err) => {
                error!(%err, "an encode failed, its chunk stays unwritten until a flush or a new write in its region");
                dirty.encode = EncodeState::Due;
                self.hold(key);
            }
        }
    }

    fn select_batch(&mut self) {
        let Self {
            backing,
            dirty,
            order,
            batch,
            ..
        } = self;
        batch.clear();
        let Some(disk) = backing.writer() else {
            return;
        };
        let mut region = None;
        let mut bytes = 0;
        for (key, held) in order.window(dirty, SCAN_ENTRIES) {
            let EncodeState::Ready(encoded) = &held.encode else {
                continue;
            };
            let size = match (held.attempt, disk.record_size(encoded)) {
                (Attempt::First, RecordSize::Bytes(size)) => Some(size),
                (Attempt::Retry, _) | (_, RecordSize::Alone) => None,
            };
            let Some(first) = region else {
                region = Some(D::region_of(key));
                batch.push(key);
                match size {
                    Some(size) => bytes = size,
                    None => return,
                }
                continue;
            };
            if D::region_of(key) != first {
                continue;
            }
            let Some(next) = size
                .and_then(|size| bytes.checked_add(size))
                .filter(|&next| next <= BATCH_BYTES && batch.len() < BATCH_RECORDS)
            else {
                return;
            };
            bytes = next;
            batch.push(key);
        }
    }

    fn write_next_batch(&mut self) {
        self.order.drop_stale(&self.dirty);
        self.select_batch();
        if self.batch.is_empty() {
            return;
        }
        let Self {
            backing,
            dirty,
            batch,
            ..
        } = self;
        let Some(disk) = backing.writer() else {
            return;
        };
        let records = batch.iter().filter_map(|&key| {
            let held = dirty.get(&key)?;
            let EncodeState::Ready(encoded) = &held.encode else {
                return None;
            };
            Some(BatchRecord {
                key,
                version: held.chunk.version,
                encoded,
            })
        });
        let written = disk.write_batch(records);
        let mut batch = mem::take(&mut self.batch);
        match written {
            Ok(()) => {
                for key in &batch {
                    self.dirty.remove(key);
                }
            }
            Err(err) => {
                error!(%err, records = batch.len(), "a batch of record writes failed, its chunks stay unwritten until a flush or a new write in their region");
                for &key in &batch {
                    self.hold(key);
                }
            }
        }
        batch.clear();
        self.batch = batch;
        self.order.drop_stale(&self.dirty);
    }

    fn hold(&mut self, key: D::Key) {
        let Some(dirty) = self.dirty.get_mut(&key) else {
            return;
        };
        for flush in &mut self.flushes {
            if dirty.place < flush.before {
                flush.ok = false;
            }
        }
        dirty.place = self.order.take_place();
        dirty.attempt = Attempt::Retry;
        let spare_keys = &mut self.spare_keys;
        self.held
            .entry(D::region_of(key))
            .or_insert_with(|| spare_keys.pop().unwrap_or_default())
            .push(key);
    }

    fn finish_flushes(&mut self, step: &mut Step<'_, Self>) -> StepWork {
        self.order.drop_stale(&self.dirty);
        let oldest = self.order.queue.front().map(|queued| queued.place);
        while let Some(flush) = self.flushes.front_mut() {
            if oldest.is_some_and(|oldest| oldest < flush.before) {
                return StepWork::RecordWrite;
            }
            let forced = self
                .backing
                .writer()
                .map_or(ForceOutcome::NothingLeft, D::force_next);
            match forced {
                ForceOutcome::Forced => return StepWork::Force,
                ForceOutcome::Failed(err) => {
                    error!(%err, "a force at the end of a flush failed");
                    flush.ok = false;
                    return StepWork::Force;
                }
                ForceOutcome::NothingLeft => {
                    step.emit(StageOutput::Flushed { ok: flush.ok });
                    self.flushes.pop_front();
                }
            }
        }
        StepWork::RecordWrite
    }

    fn has_step_work(&self) -> bool {
        for (key, dirty) in self.order.window(&self.dirty, SCAN_ENTRIES) {
            match dirty.encode {
                EncodeState::Ready(_) => return true,
                EncodeState::Due if self.open_gets.contains_key(&key) => {}
                EncodeState::Due => return self.encoding.len() < ENCODES_AHEAD,
                EncodeState::Running(_) => {}
            }
        }
        let oldest = self.order.queue.front().map(|queued| queued.place);
        self.flushes
            .front()
            .is_some_and(|flush| oldest.is_none_or(|oldest| oldest >= flush.before))
    }
}

impl<D: DiskStore> Stage for StoreStage<D> {
    const NAME: &'static str = "ChunkStore";

    type Input = StoreInput<D::Key, D::Chunk>;
    type Output = StageOutput<D::Key, D::Chunk>;
    type TaskOutput = StoreTask<D>;

    fn receive(&mut self, input: Self::Input) {
        self.inputs.push_back(input);
    }

    fn finish(&mut self, outcome: TaskOutcome<Self::TaskOutput>) {
        let id = outcome.id();
        if let Some(key) = self.decoding.remove(&id) {
            self.work_left = true;
            self.decoded(key, outcome);
            return;
        }
        let Some(key) = self.encoding.remove(&id) else {
            return;
        };
        self.work_left = true;
        if !self.dirty.get(&key).is_some_and(
            |dirty| matches!(dirty.encode, EncodeState::Running(running) if running == id),
        ) {
            return;
        }
        match outcome {
            TaskOutcome::Finished {
                output: StoreTask::Encoded(encoded),
                ..
            } => self.encoded(key, encoded),
            TaskOutcome::Finished {
                output: StoreTask::Decoded(_),
                ..
            }
            | TaskOutcome::Dropped { .. } => {
                error!(
                    "an encode ended without its record, its chunk stays unwritten until a flush or a new write in its region"
                );
                if let Some(dirty) = self.dirty.get_mut(&key) {
                    dirty.encode = EncodeState::Due;
                }
                self.hold(key);
            }
        }
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
        for answer in self.read_answers.drain(..) {
            step.emit(StageOutput::Answer(answer));
        }
        while let Some(input) = self.inputs.pop_front() {
            match input {
                StoreInput::Put { key, chunk } => self.put(key, chunk),
                StoreInput::Get { key } => self.get(key, step),
                StoreInput::Flush => self.request_flush(),
            }
        }
        self.start_encodes(step);
        if self.finish_flushes(step) == StepWork::RecordWrite {
            self.write_next_batch();
        }
        self.work_left = self.has_step_work();
    }

    fn has_work(&self) -> bool {
        !self.inputs.is_empty() || self.work_left
    }

    fn is_idle(&self) -> bool {
        self.inputs.is_empty()
            && self.flushes.is_empty()
            && self.open_gets.is_empty()
            && self.read_answers.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::versioned_chunk::ChunkVersion;
    use mcrs_engine_link::{InlineEnd, Link, Placement};
    use rustc_hash::FxHashMap;
    use std::sync::mpsc;

    #[derive(Default)]
    struct MapDisk {
        chunks: FxHashMap<u32, VersionedChunk<&'static str>>,
        failing_region: Option<u32>,
        failing_force: bool,
        skipped: Option<u32>,
        recovered: Option<u32>,
        unreadable: Vec<u32>,
        encodes: EncodeMode,
        started: Vec<Started>,
        decodes: DecodeMode,
        open_decodes: Vec<DecodeEnd<Self>>,
        encoded: Vec<u32>,
        reads: usize,
        record_writes: Vec<u32>,
        batches: Vec<Vec<u32>>,
        sizes: Vec<(&'static str, RecordSize)>,
        unforced: Vec<u32>,
        forced: Vec<u32>,
        written: Option<mpsc::Sender<(u32, VersionedChunk<&'static str>)>>,
    }

    #[derive(Default)]
    enum EncodeMode {
        #[default]
        Inline,
        Deferred,
    }

    #[derive(Default)]
    enum DecodeMode {
        #[default]
        Inline,
        Deferred,
    }

    struct Started {
        chunk: &'static str,
        end: EncodeEnd<MapDisk>,
    }

    #[derive(Debug)]
    struct Failure;

    impl std::fmt::Display for Failure {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("disk failure")
        }
    }

    impl DiskStore for MapDisk {
        type Key = u32;
        type Chunk = &'static str;
        type Encoded = &'static str;
        type Decoded = ();
        type Error = Failure;
        type Region = u32;

        fn region_of(key: u32) -> u32 {
            if key >= INTERLEAVED {
                INTERLEAVED + key % 2
            } else {
                key / 32
            }
        }

        fn read(
            &mut self,
            key: u32,
            begin: impl FnOnce() -> DecodeEnd<Self>,
        ) -> Reading<&'static str, Failure> {
            self.reads += 1;
            match self.decodes {
                DecodeMode::Inline => Reading::Done(self.finish_read(key, ())),
                DecodeMode::Deferred => {
                    self.open_decodes.push(begin());
                    Reading::Started
                }
            }
        }

        fn finish_read(&mut self, key: u32, (): ()) -> Result<DiskRead<&'static str>, Failure> {
            if self.unreadable.contains(&key) {
                return Err(Failure);
            }
            let Some(chunk) = self.chunks.get(&key).cloned() else {
                return Ok(DiskRead::Missing);
            };
            if self.recovered == Some(key) {
                return Ok(DiskRead::Recovered(chunk));
            }
            Ok(DiskRead::Found(chunk))
        }

        fn record_decision(&self, key: u32, _: &VersionedChunk<&'static str>) -> RecordDecision {
            if self.skipped == Some(key) {
                RecordDecision::Skip
            } else {
                RecordDecision::Write
            }
        }

        fn encode(
            &mut self,
            key: u32,
            chunk: &&'static str,
            begin: impl FnOnce() -> EncodeEnd<Self>,
        ) -> Encoding<&'static str, Failure> {
            self.encoded.push(key);
            match self.encodes {
                EncodeMode::Inline => Encoding::Done(Ok(chunk)),
                EncodeMode::Deferred => {
                    self.started.push(Started {
                        chunk,
                        end: begin(),
                    });
                    Encoding::Started
                }
            }
        }

        fn record_size(&self, encoded: &&'static str) -> RecordSize {
            self.sizes
                .iter()
                .find(|(chunk, _)| chunk == encoded)
                .map_or(RecordSize::Bytes(1), |(_, size)| *size)
        }

        fn write_batch<'a>(
            &mut self,
            records: impl IntoIterator<Item = BatchRecord<'a, u32, &'static str>, IntoIter: Clone>,
        ) -> Result<(), Failure> {
            let records = records.into_iter();
            let keys: Vec<u32> = records.clone().map(|record| record.key).collect();
            self.record_writes.extend(&keys);
            self.batches.push(keys);
            for record in records {
                if self.failing_region == Some(Self::region_of(record.key)) {
                    return Err(Failure);
                }
                if self
                    .chunks
                    .get(&record.key)
                    .is_none_or(|held| held.version <= record.version)
                {
                    let chunk = version(record.version.0, record.encoded);
                    if let Some(written) = &self.written {
                        let _ = written.send((record.key, chunk.clone()));
                    }
                    self.chunks.insert(record.key, chunk);
                }
                if !self.unforced.contains(&Self::region_of(record.key)) {
                    self.unforced.push(Self::region_of(record.key));
                }
            }
            Ok(())
        }

        fn force_next(&mut self) -> ForceOutcome<Failure> {
            let Some(region) = self.unforced.pop() else {
                return ForceOutcome::NothingLeft;
            };
            if mem::take(&mut self.failing_force) {
                return ForceOutcome::Failed(Failure);
            }
            self.forced.push(region);
            ForceOutcome::Forced
        }
    }

    const INTERLEAVED: u32 = 1000;

    fn version(number: u64, chunk: &'static str) -> VersionedChunk<&'static str> {
        VersionedChunk {
            version: ChunkVersion(number),
            chunk,
        }
    }

    fn put(key: u32, number: u64, chunk: &'static str) -> StoreInput<u32, &'static str> {
        StoreInput::Put {
            key,
            chunk: version(number, chunk),
        }
    }

    fn found(key: u32, number: u64, chunk: &'static str) -> StageOutput<u32, &'static str> {
        StageOutput::Answer(StoreOutput::Found {
            key,
            chunk: version(number, chunk),
        })
    }

    fn disk_of(stage: &StoreStage<MapDisk>) -> &MapDisk {
        match &stage.backing {
            Backing::None => panic!("the stage has no disk"),
            Backing::ReadOnly(disk) | Backing::ReadWrite(disk) => disk,
        }
    }

    fn disk_mut(stage: &mut StoreStage<MapDisk>) -> &mut MapDisk {
        stage.backing.reader().expect("the stage has a disk")
    }

    fn settle<D: DiskStore>(
        end: &mut InlineEnd<StoreStage<D>>,
        stage: &mut StoreStage<D>,
    ) -> Vec<StageOutput<D::Key, D::Chunk>> {
        let mut outputs = Vec::new();
        loop {
            outputs.extend(end.step(stage));
            if !stage.has_work() {
                return outputs;
            }
        }
    }

    fn answers(
        placement: Placement,
        disk: MapDisk,
        inputs: Vec<StoreInput<u32, &'static str>>,
    ) -> Vec<StageOutput<u32, &'static str>> {
        let mut link = Link::new(StoreStage::new(Backing::ReadWrite(disk)), placement);
        for input in inputs {
            link.send(input);
        }
        bevy_tasks::block_on(link.answered());
        link.outputs().collect()
    }

    #[test]
    fn a_get_sees_the_latest_put_before_it_and_never_an_older_one() {
        for placement in [Placement::Inline, Placement::Thread] {
            let outputs = answers(
                placement,
                MapDisk::default(),
                vec![
                    StoreInput::Get { key: 1 },
                    put(1, 2, "second"),
                    put(1, 1, "first, late"),
                    StoreInput::Get { key: 1 },
                ],
            );
            assert_eq!(
                outputs,
                [
                    StageOutput::Answer(StoreOutput::Missing { key: 1 }),
                    found(1, 2, "second"),
                ],
                "{placement:?}"
            );
        }
    }

    #[test]
    fn a_chunk_that_only_the_disk_holds_is_read_from_it() {
        let mut disk = MapDisk::default();
        disk.chunks.insert(7, version(3, "saved"));
        let outputs = answers(Placement::Inline, disk, vec![StoreInput::Get { key: 7 }]);
        assert_eq!(outputs, [found(7, 3, "saved")]);
    }

    #[test]
    fn a_recovered_chunk_is_answered_and_written_again_with_no_put() {
        let mut disk = MapDisk::default();
        disk.chunks.insert(7, version(3, "recovered"));
        disk.recovered = Some(7);
        let mut stage = StoreStage::new(Backing::ReadWrite(disk));
        let mut end = InlineEnd::new();
        stage.receive(StoreInput::Get { key: 7 });
        assert_eq!(settle(&mut end, &mut stage), [found(7, 3, "recovered")]);
        assert_eq!(disk_of(&stage).record_writes, [7]);
    }

    #[test]
    fn a_get_does_not_keep_a_chunk_that_only_the_disk_holds() {
        let mut disk = MapDisk::default();
        disk.chunks.insert(7, version(3, "first"));
        let mut stage = StoreStage::new(Backing::ReadWrite(disk));
        let mut end = InlineEnd::new();
        stage.receive(StoreInput::Get { key: 7 });
        let first: Vec<_> = end.step(&mut stage).collect();
        disk_mut(&mut stage).chunks.insert(7, version(4, "second"));
        stage.receive(StoreInput::Get { key: 7 });
        let second: Vec<_> = end.step(&mut stage).collect();
        assert_eq!(first, [found(7, 3, "first")]);
        assert_eq!(second, [found(7, 4, "second")]);
    }

    #[test]
    fn a_step_answers_every_waiting_get_and_then_writes_one_batch() {
        let mut stage = StoreStage::new(Backing::ReadWrite(MapDisk::default()));
        let mut end = InlineEnd::new();
        for key in 0..10 {
            stage.receive(put(key, 1, "cold"));
        }
        stage.receive(put(40, 1, "other region"));
        stage.receive(StoreInput::Get { key: 1 });
        let batch: Vec<_> = end.step(&mut stage).collect();
        assert_eq!(batch, [found(1, 1, "cold")]);
        assert_eq!(disk_of(&stage).reads, 0);
        assert_eq!(disk_of(&stage).batches, [Vec::from_iter(0..10)]);

        stage.receive(StoreInput::Get { key: 70 });
        stage.receive(StoreInput::Get { key: 71 });
        let late: Vec<_> = end.step(&mut stage).collect();
        assert_eq!(
            late,
            [
                StageOutput::Answer(StoreOutput::Missing { key: 70 }),
                StageOutput::Answer(StoreOutput::Missing { key: 71 }),
            ]
        );
        assert_eq!(disk_of(&stage).batches, [Vec::from_iter(0..10), vec![40]]);
    }

    #[test]
    fn a_batch_takes_the_ready_columns_of_the_first_region_until_a_limit() {
        let half = RecordSize::Bytes(BATCH_BYTES / 2);
        let sizes = vec![
            ("half", half),
            ("more than half", RecordSize::Bytes(BATCH_BYTES / 2 + 1)),
            ("past the limit", RecordSize::Bytes(BATCH_BYTES * 2)),
            ("alone", RecordSize::Alone),
        ];
        let cases: [(&[(u32, &'static str)], &[&[u32]]); 5] = [
            (&[(1, "half"), (2, "half"), (3, "half")], &[&[1, 2], &[3]]),
            (&[(1, "past the limit"), (2, "small")], &[&[1], &[2]]),
            (
                &[(1, "half"), (2, "more than half"), (3, "small")],
                &[&[1], &[2, 3]],
            ),
            (
                &[(1, "small"), (2, "alone"), (3, "small")],
                &[&[1], &[2], &[3]],
            ),
            (
                &[(1, "small"), (40, "small"), (2, "small")],
                &[&[1, 2], &[40]],
            ),
        ];
        for (puts, expected) in cases {
            let disk = MapDisk {
                sizes: sizes.clone(),
                ..MapDisk::default()
            };
            let mut stage = StoreStage::new(Backing::ReadWrite(disk));
            let mut end = InlineEnd::new();
            for &(key, chunk) in puts {
                stage.receive(put(key, 1, chunk));
            }
            assert!(settle(&mut end, &mut stage).is_empty());
            assert_eq!(disk_of(&stage).batches, expected, "{puts:?}");
        }
    }

    #[test]
    fn a_batch_takes_32_ready_columns_of_its_region_past_the_columns_of_another_region() {
        let mut stage = StoreStage::new(Backing::ReadWrite(MapDisk::default()));
        let mut end = InlineEnd::new();
        let keys = INTERLEAVED..INTERLEAVED + 80;
        for key in keys.clone() {
            stage.receive(put(key, 1, "interleaved"));
        }
        assert!(settle(&mut end, &mut stage).is_empty());
        let (even, odd): (Vec<u32>, Vec<u32>) = keys.partition(|key| key % 2 == 0);
        assert_eq!(
            disk_of(&stage).batches,
            [&even[..32], &odd[..32], &even[32..], &odd[32..]]
        );
    }

    #[test]
    fn a_batch_passes_over_a_column_whose_encode_runs() {
        let disk = MapDisk {
            encodes: EncodeMode::Deferred,
            ..MapDisk::default()
        };
        let mut stage = StoreStage::new(Backing::ReadWrite(disk));
        let mut end = InlineEnd::new();
        for key in [1, 2, 40, 3] {
            stage.receive(put(key, 1, "cold"));
        }
        assert!(settle(&mut end, &mut stage).is_empty());
        let mut started = mem::take(&mut disk_mut(&mut stage).started);
        let first = started.remove(0);
        for started in started {
            started.end.finish(Ok(started.chunk));
        }
        assert!(settle(&mut end, &mut stage).is_empty());
        assert_eq!(disk_of(&stage).batches, [vec![2, 3], vec![40]]);

        first.end.finish(Ok(first.chunk));
        assert!(settle(&mut end, &mut stage).is_empty());
        assert_eq!(disk_of(&stage).batches, [vec![2, 3], vec![40], vec![1]]);
    }

    #[test]
    fn an_inline_link_writes_every_dirty_column_with_no_flush() {
        let (written, on_disk) = mpsc::channel();
        let disk = MapDisk {
            written: Some(written),
            ..MapDisk::default()
        };
        let mut link = Link::new(StoreStage::new(Backing::ReadWrite(disk)), Placement::Inline);
        link.send(put(1, 1, "a"));
        link.send(put(40, 1, "b"));
        bevy_tasks::block_on(link.answered());
        let on_disk: FxHashMap<_, _> = on_disk.try_iter().collect();
        assert_eq!(
            on_disk,
            FxHashMap::from_iter([(1, version(1, "a")), (40, version(1, "b"))])
        );
    }

    #[test]
    fn the_oldest_dirty_column_is_written_first_with_its_latest_chunk() {
        let mut stage = StoreStage::new(Backing::ReadWrite(MapDisk::default()));
        let mut end = InlineEnd::new();
        stage.receive(put(40, 1, "first"));
        stage.receive(put(1, 1, "a"));
        stage.receive(put(40, 2, "second"));
        stage.receive(put(2, 1, "b"));
        assert!(settle(&mut end, &mut stage).is_empty());
        let disk = disk_of(&stage);
        assert_eq!(disk.record_writes, [40, 1, 2]);
        assert_eq!(disk.chunks.get(&40), Some(&version(2, "second")));
    }

    #[test]
    fn a_flush_forces_one_file_per_step_after_its_record_writes_and_then_answers() {
        let mut stage = StoreStage::new(Backing::ReadWrite(MapDisk::default()));
        let mut end = InlineEnd::new();
        stage.receive(put(4, 1, "cold"));
        stage.receive(put(40, 1, "cold"));
        stage.receive(StoreInput::Flush);
        stage.receive(put(70, 1, "after the flush"));

        let mut steps = Vec::new();
        for _ in 0..5 {
            let outputs: Vec<_> = end.step(&mut stage).collect();
            let disk = disk_of(&stage);
            steps.push((outputs, disk.record_writes.clone(), disk.forced.clone()));
        }
        let flushed = || vec![StageOutput::Flushed { ok: true }];
        assert_eq!(
            steps,
            [
                (vec![], vec![4], vec![]),
                (vec![], vec![4, 40], vec![]),
                (vec![], vec![4, 40], vec![1]),
                (vec![], vec![4, 40], vec![1, 0]),
                (flushed(), vec![4, 40, 70], vec![1, 0]),
            ]
        );

        disk_mut(&mut stage).failing_force = true;
        stage.receive(StoreInput::Flush);
        assert_eq!(
            settle(&mut end, &mut stage),
            [StageOutput::Flushed { ok: false }]
        );
    }

    #[test]
    fn a_failed_column_is_retried_only_on_a_flush_or_a_put_in_its_region() {
        let disk = MapDisk {
            failing_region: Some(0),
            ..MapDisk::default()
        };
        let mut stage = StoreStage::new(Backing::ReadWrite(disk));
        let mut end = InlineEnd::new();
        stage.receive(put(1, 1, "damaged region"));
        stage.receive(put(40, 1, "healthy region"));
        assert!(settle(&mut end, &mut stage).is_empty());
        assert_eq!(disk_of(&stage).record_writes, [1, 40]);

        stage.receive(StoreInput::Get { key: 1 });
        stage.receive(put(41, 1, "another healthy column"));
        assert_eq!(
            settle(&mut end, &mut stage),
            [found(1, 1, "damaged region")]
        );
        assert_eq!(disk_of(&stage).record_writes, [1, 40, 41]);

        stage.receive(put(2, 1, "same damaged region"));
        assert!(settle(&mut end, &mut stage).is_empty());
        assert_eq!(
            disk_of(&stage).batches,
            [vec![1], vec![40], vec![41], vec![1], vec![2]]
        );

        stage.receive(StoreInput::Flush);
        assert_eq!(
            settle(&mut end, &mut stage),
            [StageOutput::Flushed { ok: false }]
        );
        assert_eq!(disk_of(&stage).record_writes, [1, 40, 41, 1, 2, 1, 2]);
        assert_eq!(disk_of(&stage).encoded, [1, 40, 41, 1, 2, 1, 2]);

        disk_mut(&mut stage).failing_region = None;
        stage.receive(StoreInput::Flush);
        assert_eq!(
            settle(&mut end, &mut stage),
            [StageOutput::Flushed { ok: true }]
        );
        assert_eq!(
            disk_of(&stage).chunks.get(&1),
            Some(&version(1, "damaged region"))
        );
    }

    #[test]
    fn a_store_with_no_disk_keeps_its_chunks_through_a_flush() {
        let mut stage = StoreStage::new(Backing::<MapDisk>::None);
        let mut end = InlineEnd::new();
        stage.receive(put(4, 1, "edit"));
        stage.receive(StoreInput::Flush);
        assert_eq!(
            settle(&mut end, &mut stage),
            [StageOutput::Flushed { ok: true }]
        );
        stage.receive(StoreInput::Get { key: 4 });
        assert_eq!(settle(&mut end, &mut stage), [found(4, 1, "edit")]);
    }

    #[test]
    fn a_read_only_store_keeps_its_puts_and_never_writes_to_its_disk() {
        use StoreInput::{Flush, Get};
        let flushed = || StageOutput::Flushed { ok: true };
        let missing = StageOutput::Answer(StoreOutput::Missing { key: 1 });
        let cases = [
            (
                "a column that the disk does not hold",
                vec![Get { key: 1 }, put(1, 1, "edit"), Flush, Get { key: 1 }],
                vec![missing, flushed(), found(1, 1, "edit")],
            ),
            (
                "a column that the disk holds",
                vec![Get { key: 7 }, put(7, 4, "edit"), Flush, Get { key: 7 }],
                vec![found(7, 3, "saved"), flushed(), found(7, 4, "edit")],
            ),
            (
                "a recovered column",
                vec![Get { key: 8 }, Flush, Get { key: 8 }],
                vec![
                    found(8, 3, "recovered"),
                    flushed(),
                    found(8, 3, "recovered"),
                ],
            ),
            (
                "a generated and an older chunk after an edit",
                vec![
                    put(1, 0, "gen"),
                    put(1, 2, "edit"),
                    put(1, 0, "gen"),
                    put(1, 1, "older"),
                    Flush,
                    Get { key: 1 },
                ],
                vec![flushed(), found(1, 2, "edit")],
            ),
        ];
        for (name, inputs, expected) in cases {
            let mut stage = StoreStage::new(Backing::ReadOnly(MapDisk {
                chunks: FxHashMap::from_iter([
                    (7, version(3, "saved")),
                    (8, version(3, "recovered")),
                ]),
                recovered: Some(8),
                unforced: vec![0],
                ..MapDisk::default()
            }));
            let mut end = InlineEnd::new();
            let mut outputs = Vec::new();
            for input in inputs {
                stage.receive(input);
                outputs.extend(settle(&mut end, &mut stage));
            }
            assert_eq!(outputs, expected, "{name}");
            assert!(stage.is_idle(), "{name}");
            assert!(stage.order.queue.is_empty(), "{name}");
            let disk = disk_of(&stage);
            assert!(disk.encoded.is_empty(), "{name}");
            assert!(disk.batches.is_empty(), "{name}");
            assert!(disk.forced.is_empty(), "{name}");
        }
    }

    #[test]
    fn an_open_decode_holds_the_writes_of_its_key_and_gives_each_get_one_answer() {
        use StoreInput::Get;
        let unreadable = || StageOutput::Answer(StoreOutput::Unreadable { key: 1 });
        let flushed = || StageOutput::Flushed { ok: true };
        let saved = || version(3, "saved");
        let edit = || version(4, "edit");
        type Outputs = Vec<StageOutput<u32, &'static str>>;
        enum Decode {
            Finished,
            Dropped,
        }
        struct Case {
            name: &'static str,
            recovered: Option<u32>,
            inputs: Vec<StoreInput<u32, &'static str>>,
            while_open: (Outputs, Vec<u32>),
            decode: Decode,
            after: (Outputs, Vec<u32>),
            on_disk: VersionedChunk<&'static str>,
        }
        let cases = [
            Case {
                name: "a write that arrives during the decode",
                recovered: None,
                inputs: vec![Get { key: 1 }, put(1, 4, "edit"), put(2, 1, "other")],
                while_open: (vec![], vec![2]),
                decode: Decode::Finished,
                after: (vec![found(1, 4, "edit")], vec![2, 1]),
                on_disk: edit(),
            },
            Case {
                name: "a write over a recovered chunk, with a flush",
                recovered: Some(1),
                inputs: vec![Get { key: 1 }, put(1, 4, "edit"), StoreInput::Flush],
                while_open: (vec![], vec![]),
                decode: Decode::Finished,
                after: (vec![found(1, 4, "edit"), flushed()], vec![1]),
                on_disk: edit(),
            },
            Case {
                name: "two gets of one key",
                recovered: None,
                inputs: vec![Get { key: 1 }, Get { key: 1 }],
                while_open: (vec![], vec![]),
                decode: Decode::Finished,
                after: (vec![found(1, 3, "saved"), found(1, 3, "saved")], vec![]),
                on_disk: saved(),
            },
            Case {
                name: "a dropped decode",
                recovered: None,
                inputs: vec![Get { key: 1 }, Get { key: 1 }],
                while_open: (vec![], vec![]),
                decode: Decode::Dropped,
                after: (vec![unreadable(), unreadable()], vec![]),
                on_disk: saved(),
            },
        ];
        for case in cases {
            let name = case.name;
            let mut disk = MapDisk {
                decodes: DecodeMode::Deferred,
                recovered: case.recovered,
                ..MapDisk::default()
            };
            disk.chunks.insert(1, saved());
            let mut stage = StoreStage::new(Backing::ReadWrite(disk));
            let mut end = InlineEnd::new();
            for input in case.inputs {
                stage.receive(input);
            }
            let outputs = settle(&mut end, &mut stage);
            let while_open = (outputs, disk_of(&stage).record_writes.clone());
            assert_eq!(while_open, case.while_open, "{name}");
            assert!(!stage.is_idle(), "{name}");

            let open = mem::take(&mut disk_mut(&mut stage).open_decodes);
            let Ok([decode]) = <[_; 1]>::try_from(open) else {
                panic!("{name}: one decode is open");
            };
            match case.decode {
                Decode::Finished => decode.finish(()),
                Decode::Dropped => drop(decode),
            }
            let outputs = settle(&mut end, &mut stage);
            let after = (outputs, disk_of(&stage).record_writes.clone());
            assert_eq!(after, case.after, "{name}");
            assert!(stage.is_idle(), "{name}");
            assert_eq!(
                disk_of(&stage).chunks.get(&1),
                Some(&case.on_disk),
                "{name}"
            );
        }
    }

    #[test]
    fn an_encode_of_a_replaced_chunk_is_never_written_even_when_it_ends_last() {
        let disk = MapDisk {
            encodes: EncodeMode::Deferred,
            ..MapDisk::default()
        };
        let mut stage = StoreStage::new(Backing::ReadWrite(disk));
        let mut end = InlineEnd::new();
        stage.receive(put(1, 1, "first"));
        assert!(settle(&mut end, &mut stage).is_empty());
        stage.receive(put(1, 1, "same revision"));
        stage.receive(StoreInput::Flush);
        assert!(settle(&mut end, &mut stage).is_empty());
        assert_eq!(disk_of(&stage).encoded, [1, 1]);

        let started = mem::take(&mut disk_mut(&mut stage).started);
        for started in started.into_iter().rev() {
            started.end.finish(Ok(started.chunk));
        }
        assert_eq!(
            settle(&mut end, &mut stage),
            [StageOutput::Flushed { ok: true }]
        );
        let disk = disk_of(&stage);
        assert_eq!(disk.record_writes, [1]);
        assert_eq!(disk.chunks.get(&1), Some(&version(1, "same revision")));
    }

    #[test]
    fn a_skipped_column_is_never_encoded_or_written_and_completes_a_flush() {
        let disk = MapDisk {
            skipped: Some(1),
            ..MapDisk::default()
        };
        let mut stage = StoreStage::new(Backing::ReadWrite(disk));
        let mut end = InlineEnd::new();
        stage.receive(put(1, 1, "skipped"));
        stage.receive(put(2, 1, "written"));
        stage.receive(StoreInput::Flush);
        assert_eq!(
            settle(&mut end, &mut stage),
            [StageOutput::Flushed { ok: true }]
        );
        stage.receive(StoreInput::Get { key: 1 });
        assert_eq!(
            settle(&mut end, &mut stage),
            [StageOutput::Answer(StoreOutput::Missing { key: 1 })]
        );
        let disk = disk_of(&stage);
        assert_eq!(disk.encoded, [2]);
        assert_eq!(disk.record_writes, [2]);
    }

    #[test]
    fn a_generated_put_never_replaces_a_written_chunk_also_after_a_flush() {
        use StoreInput::{Flush, Get};
        let flushed = StageOutput::Flushed { ok: true };
        let unreadable = StageOutput::Answer(StoreOutput::Unreadable { key: 1 });
        let cases = [
            (
                "over an unflushed write",
                vec![],
                vec![put(1, 1, "edit"), put(1, 0, "gen"), Get { key: 1 }],
                vec![found(1, 1, "edit")],
                1,
            ),
            (
                "over a write that a flush drained",
                vec![],
                vec![put(1, 1, "edit"), Flush, put(1, 0, "gen"), Get { key: 1 }],
                vec![flushed.clone(), found(1, 1, "edit")],
                1,
            ),
            (
                "a lit copy replaces the generated one",
                vec![],
                vec![put(1, 0, "gen"), Flush, put(1, 0, "lit"), Get { key: 1 }],
                vec![flushed.clone(), found(1, 0, "lit")],
                2,
            ),
            (
                "over a written record that a read did not read",
                vec![1],
                vec![
                    put(1, 1, "edit"),
                    Flush,
                    Get { key: 1 },
                    put(1, 0, "gen"),
                    Flush,
                ],
                vec![flushed.clone(), unreadable.clone(), flushed.clone()],
                1,
            ),
            (
                "over a write that came after the failed read",
                vec![1],
                vec![
                    Get { key: 1 },
                    put(1, 0, "gen"),
                    put(1, 1, "edit"),
                    Flush,
                    put(1, 0, "gen"),
                    Flush,
                ],
                vec![unreadable, flushed.clone(), flushed],
                2,
            ),
        ];
        for (name, unreadable, inputs, expected, writes) in cases {
            let mut stage = StoreStage::new(Backing::ReadWrite(MapDisk {
                unreadable,
                ..MapDisk::default()
            }));
            let mut end = InlineEnd::new();
            let mut outputs = Vec::new();
            for input in inputs {
                stage.receive(input);
                outputs.extend(settle(&mut end, &mut stage));
            }
            assert_eq!(outputs, expected, "{name}");
            assert_eq!(disk_of(&stage).record_writes.len(), writes, "{name}");
        }
    }
}
