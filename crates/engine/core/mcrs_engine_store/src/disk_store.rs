use core::fmt::{Debug, Display};
use core::hash::Hash;

use mcrs_engine_link::TaskEnd;

use crate::versioned_chunk::{ChunkVersion, VersionedChunk};

pub trait DiskStore: Send + 'static {
    type Key: Copy + Debug + Eq + Hash + Send + 'static;
    type Chunk: Clone + Send + 'static;
    type Encoded: Send + 'static;
    type Error: Display + Send + 'static;
    type Region: Copy + Eq + Hash + Send + 'static;

    fn region_of(key: Self::Key) -> Self::Region;

    fn read(&mut self, key: Self::Key) -> Result<DiskRead<Self::Chunk>, Self::Error>;

    fn record_decision(
        &self,
        key: Self::Key,
        chunk: &VersionedChunk<Self::Chunk>,
    ) -> RecordDecision {
        let _ = (key, chunk);
        RecordDecision::Write
    }

    fn encode(
        &mut self,
        key: Self::Key,
        chunk: &Self::Chunk,
        begin: impl FnOnce() -> EncodeEnd<Self::Encoded, Self::Error>,
    ) -> Encoding<Self::Encoded, Self::Error>;

    fn record_size(&self, encoded: &Self::Encoded) -> RecordSize {
        let _ = encoded;
        RecordSize::Bytes(0)
    }

    fn write_batch<'a>(
        &mut self,
        records: impl IntoIterator<Item = BatchRecord<'a, Self::Key, Self::Encoded>, IntoIter: Clone>,
    ) -> Result<(), Self::Error>;

    fn begin_flush(&mut self) {}

    fn force_next(&mut self) -> ForceOutcome<Self::Error> {
        ForceOutcome::NothingLeft
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskRead<C> {
    Missing,
    Found(VersionedChunk<C>),
    Recovered(VersionedChunk<C>),
}

impl<C> DiskRead<C> {
    #[must_use]
    pub fn chunk(self) -> Option<VersionedChunk<C>> {
        match self {
            Self::Missing => None,
            Self::Found(chunk) | Self::Recovered(chunk) => Some(chunk),
        }
    }
}

#[derive(Debug)]
pub struct BatchRecord<'a, K, E> {
    pub key: K,
    pub version: ChunkVersion,
    pub encoded: &'a E,
}

impl<K: Copy, E> Clone for BatchRecord<'_, K, E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Copy, E> Copy for BatchRecord<'_, K, E> {}

pub struct EncodeEnd<E, Err> {
    end: TaskEnd<Result<E, Err>>,
}

impl<E, Err> EncodeEnd<E, Err> {
    pub(crate) fn new(end: TaskEnd<Result<E, Err>>) -> Self {
        Self { end }
    }

    pub fn finish(self, encoded: Result<E, Err>) {
        self.end.finish(encoded);
    }
}

#[derive(Debug)]
pub enum Encoding<E, Err> {
    Done(Result<E, Err>),
    Started,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ForceOutcome<E> {
    NothingLeft,
    Forced,
    Failed(E),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordDecision {
    Write,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordSize {
    Bytes(u64),
    Alone,
}
