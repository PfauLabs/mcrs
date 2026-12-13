use core::hash::Hash;
use std::collections::VecDeque;

use mcrs_engine_link::TaskId;
use rustc_hash::FxHashMap;

use crate::versioned_chunk::VersionedChunk;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct WritePlace(u64);

impl WritePlace {
    pub(crate) const FIRST: Self = Self(0);

    pub(crate) fn following(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

pub(crate) struct Dirty<C, E> {
    pub(crate) chunk: VersionedChunk<C>,
    pub(crate) place: WritePlace,
    pub(crate) encode: EncodeState<E>,
    pub(crate) attempt: Attempt,
}

impl<C, E> Dirty<C, E> {
    pub(crate) fn new(chunk: VersionedChunk<C>, place: WritePlace) -> Self {
        Self {
            chunk,
            place,
            encode: EncodeState::Due,
            attempt: Attempt::First,
        }
    }
}

pub(crate) enum EncodeState<E> {
    Due,
    Running(TaskId),
    Ready(E),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Attempt {
    First,
    Retry,
}

pub(crate) struct Queued<K> {
    pub(crate) key: K,
    pub(crate) place: WritePlace,
}

pub(crate) struct WriteOrder<K> {
    pub(crate) queue: VecDeque<Queued<K>>,
    pub(crate) next_place: WritePlace,
}

impl<K: Copy + Eq + Hash> WriteOrder<K> {
    pub(crate) fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            next_place: WritePlace::FIRST,
        }
    }

    pub(crate) fn take_place(&mut self) -> WritePlace {
        let place = self.next_place;
        self.next_place = place.following();
        place
    }

    pub(crate) fn push(&mut self, key: K) -> WritePlace {
        let place = self.take_place();
        self.queue.push_back(Queued { key, place });
        place
    }

    pub(crate) fn current<'a, C, E>(
        dirty: &'a FxHashMap<K, Dirty<C, E>>,
        queued: &Queued<K>,
    ) -> Option<&'a Dirty<C, E>> {
        dirty
            .get(&queued.key)
            .filter(|held| held.place == queued.place)
    }

    pub(crate) fn drop_stale<C, E>(&mut self, dirty: &FxHashMap<K, Dirty<C, E>>) {
        while let Some(queued) = self.queue.front() {
            if Self::current(dirty, queued).is_some() {
                return;
            }
            self.queue.pop_front();
        }
    }

    pub(crate) fn window<'a, C, E>(
        &'a self,
        dirty: &'a FxHashMap<K, Dirty<C, E>>,
        len: usize,
    ) -> impl Iterator<Item = (K, &'a Dirty<C, E>)> {
        self.queue
            .iter()
            .filter_map(|queued| Some((queued.key, Self::current(dirty, queued)?)))
            .take(len)
    }
}
