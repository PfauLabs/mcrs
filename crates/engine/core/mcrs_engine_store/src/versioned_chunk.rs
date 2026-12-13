use core::hash::Hash;

use rustc_hash::FxHashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChunkVersion(pub u64);

impl ChunkVersion {
    #[must_use]
    pub fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionedChunk<C> {
    pub version: ChunkVersion,
    pub chunk: C,
}

pub fn keep_latest<K: Eq + Hash, C>(
    held: &mut FxHashMap<K, VersionedChunk<C>>,
    key: K,
    chunk: VersionedChunk<C>,
) {
    if held
        .get(&key)
        .is_none_or(|current| current.version <= chunk.version)
    {
        held.insert(key, chunk);
    }
}
