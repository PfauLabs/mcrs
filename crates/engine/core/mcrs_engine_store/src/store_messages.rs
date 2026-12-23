use crate::versioned_chunk::VersionedChunk;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreInput<K, C> {
    Put { key: K, chunk: VersionedChunk<C> },
    Get { key: K },
    Flush,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreOutput<K, C> {
    Found { key: K, chunk: VersionedChunk<C> },
    Missing { key: K },
    Unreadable { key: K },
    Failed { key: K },
}

impl<K, C> StoreOutput<K, C> {
    #[must_use]
    pub fn key(&self) -> &K {
        match self {
            Self::Found { key, .. }
            | Self::Missing { key }
            | Self::Unreadable { key }
            | Self::Failed { key } => key,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreAnswer<R, K, C> {
    pub to: R,
    pub output: StoreOutput<K, C>,
}
