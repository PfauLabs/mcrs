use crate::versioned_chunk::VersionedChunk;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreInput<K, C> {
    Put { key: K, chunk: VersionedChunk<C> },
    PutProvisional { key: K, chunk: C },
    Settle { key: K, chunk: C },
    Release { key: K },
    Get { key: K },
    Flush,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreOutput<K, C> {
    Found { key: K, chunk: VersionedChunk<C> },
    Provisional { key: K, chunk: C },
    Missing { key: K },
    Unreadable { key: K },
    Failed { key: K },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreAnswer<R, K, C> {
    pub to: R,
    pub output: StoreOutput<K, C>,
}
