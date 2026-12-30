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
