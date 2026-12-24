use core::convert::Infallible;
use core::fmt::{Debug, Display};
use core::hash::Hash;
use core::marker::PhantomData;

use rustc_hash::FxHashMap;

use crate::disk_store::{
    BatchRecord, DecodeEnd, DiskRead, DiskStore, EncodeEnd, Encoding, Reading,
};
use crate::versioned_chunk::{VersionedChunk, keep_latest};

#[derive(Debug)]
pub struct MemoryDisk<K, C, E = Infallible> {
    chunks: FxHashMap<K, VersionedChunk<C>>,
    error: PhantomData<fn() -> E>,
}

impl<K, C, E> MemoryDisk<K, C, E> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            chunks: FxHashMap::default(),
            error: PhantomData,
        }
    }
}

impl<K: Eq + Hash, C: Clone, E> MemoryDisk<K, C, E> {
    #[must_use]
    pub fn read_chunk(&self, key: K) -> DiskRead<C> {
        self.chunks
            .get(&key)
            .cloned()
            .map_or(DiskRead::Missing, DiskRead::Found)
    }
}

impl<K, C, E> Default for MemoryDisk<K, C, E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, C, E> DiskStore for MemoryDisk<K, C, E>
where
    K: Copy + Debug + Eq + Hash + Send + 'static,
    C: Clone + Send + 'static,
    E: Display + Send + 'static,
{
    type Key = K;
    type Chunk = C;
    type Encoded = C;
    type Decoded = Infallible;
    type Error = E;
    type Region = ();

    fn region_of(_: K) {}

    fn read(&mut self, key: K, _: impl FnOnce() -> DecodeEnd<Self>) -> Reading<C, E> {
        Reading::Done(Ok(self.read_chunk(key)))
    }

    fn finish_read(&mut self, _: K, decoded: Infallible) -> Result<DiskRead<C>, E> {
        match decoded {}
    }

    fn encode(&mut self, _: K, chunk: &C, _: impl FnOnce() -> EncodeEnd<Self>) -> Encoding<C, E> {
        Encoding::Done(Ok(chunk.clone()))
    }

    fn write_batch<'a>(
        &mut self,
        records: impl IntoIterator<Item = BatchRecord<'a, K, C>, IntoIter: Clone>,
    ) -> Result<(), E> {
        for record in records {
            keep_latest(
                &mut self.chunks,
                record.key,
                VersionedChunk {
                    version: record.version,
                    chunk: record.encoded.clone(),
                },
            );
        }
        Ok(())
    }
}
