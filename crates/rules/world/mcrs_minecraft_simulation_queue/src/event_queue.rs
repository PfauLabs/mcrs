use crate::section::{SectionOrder, bytes, section_order, table_bytes};
use crate::tick_queue::Queued;
use mcrs_minecraft_random_tick::SubTick;
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};
use rustc_hash::FxHashSet;
use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;
use std::fmt::Debug;
use std::hash::Hash;
use std::mem::take;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockEvent<B> {
    pub pos: BlockPos,
    pub block: B,
    pub a: i32,
    pub b: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueuedEvent<B> {
    pub sequence: SubTick,
    pub event: BlockEvent<B>,
}

impl<B> QueuedEvent<B> {
    fn section(&self) -> SectionPos {
        SectionPos::from(self.event.pos)
    }

    fn order(&self) -> (SubTick, SectionOrder, usize) {
        (
            self.sequence,
            section_order(self.section()),
            LocalPos::from(self.event.pos).index(),
        )
    }
}

#[derive(Clone, Copy, Debug)]
struct Pending<B> {
    queued: u64,
    event: QueuedEvent<B>,
}

impl<B> Pending<B> {
    fn order(&self) -> (SubTick, SectionOrder, usize) {
        self.event.order()
    }

    fn rank(&self) -> (SubTick, SectionOrder, usize, u64) {
        let (sequence, section, local) = self.event.order();
        (sequence, section, local, self.queued)
    }
}

impl<B> PartialEq for Pending<B> {
    fn eq(&self, other: &Self) -> bool {
        self.rank() == other.rank()
    }
}

impl<B> Eq for Pending<B> {}

impl<B> PartialOrd for Pending<B> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<B> Ord for Pending<B> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrainEnd {
    pub deferred: u32,
    pub left_by_bound: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drained<B> {
    Event(QueuedEvent<B>),
    Done(DrainEnd),
}

#[derive(Clone, Debug)]
pub struct EventQueue<B> {
    pending: BinaryHeap<Reverse<Pending<B>>>,
    undelivered: FxHashSet<BlockEvent<B>>,
    deferred: Vec<Pending<B>>,
    taken: Vec<Pending<B>>,
    next_queued: u64,
    taken_this_drain: u32,
}

impl<B> Default for EventQueue<B> {
    fn default() -> Self {
        Self {
            pending: BinaryHeap::new(),
            undelivered: FxHashSet::default(),
            deferred: Vec::new(),
            taken: Vec::new(),
            next_queued: 0,
            taken_this_drain: 0,
        }
    }
}

impl<B: Copy + Eq + Hash + Debug> EventQueue<B> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn queue(&mut self, event: QueuedEvent<B>) -> Queued {
        if !self.undelivered.insert(event.event) {
            return Queued::Duplicate;
        }
        if self.next_queued.checked_add(1).is_none() {
            self.renumber();
        }
        let queued = self.next_queued;
        self.next_queued = queued.saturating_add(1);
        self.pending.push(Reverse(Pending { queued, event }));
        Queued::Accepted
    }

    pub fn next_eligible<E>(&mut self, bound: u32, mut eligible: E) -> Drained<B>
    where
        E: FnMut(SectionPos) -> bool,
    {
        while self.taken_this_drain < bound {
            let Some(Reverse(pending)) = self.pending.pop() else {
                break;
            };
            if eligible(pending.event.section()) {
                self.taken_this_drain = self.taken_this_drain.saturating_add(1);
                self.undelivered.remove(&pending.event.event);
                return Drained::Event(pending.event);
            }
            self.deferred.push(pending);
        }
        let end = DrainEnd {
            deferred: u32::try_from(self.deferred.len()).unwrap_or(u32::MAX),
            left_by_bound: u32::try_from(self.pending.len()).unwrap_or(u32::MAX),
        };
        self.taken_this_drain = 0;
        self.pending.extend(self.deferred.drain(..).map(Reverse));
        Drained::Done(end)
    }

    pub fn absorb(&mut self, other: EventQueue<B>) {
        let deferred = merge(
            in_order(take(&mut self.deferred)),
            in_order(other.deferred),
            Pending::order,
        );
        let pending = merge(
            sorted(take(&mut self.pending)),
            sorted(other.pending),
            Pending::order,
        );
        self.undelivered.clear();
        self.next_queued = 0;
        let deferred = deferred
            .into_iter()
            .map(|pending| (Waiting::Deferred, pending));
        let pending = pending
            .into_iter()
            .map(|pending| (Waiting::Pending, pending));
        for (waiting, mut pending) in merge(deferred, pending, |(_, pending)| pending.order()) {
            if !self.undelivered.insert(pending.event.event) {
                continue;
            }
            pending.queued = self.next_queued;
            self.next_queued = self.next_queued.saturating_add(1);
            match waiting {
                Waiting::Deferred => self.deferred.push(pending),
                Waiting::Pending => self.pending.push(Reverse(pending)),
            }
        }
    }

    fn renumber(&mut self) {
        self.deferred.sort_unstable();
        self.taken
            .extend(self.pending.drain().map(|Reverse(pending)| pending));
        self.taken.sort_unstable();
        let mut deferred = self.deferred.iter_mut().peekable();
        let mut waiting = self.taken.iter_mut().peekable();
        let mut queued = 0u64;
        loop {
            let next = match (deferred.peek(), waiting.peek()) {
                (Some(x), Some(y)) if y.order() < x.order() => waiting.next(),
                (Some(_), _) => deferred.next(),
                (None, _) => waiting.next(),
            };
            let Some(next) = next else {
                break;
            };
            next.queued = queued;
            queued = queued.saturating_add(1);
        }
        self.next_queued = queued;
        self.pending.extend(self.taken.drain(..).map(Reverse));
    }

    pub fn split_off<M>(&mut self, mut moves: M) -> EventQueue<B>
    where
        M: FnMut(SectionPos) -> bool,
    {
        let mut split = EventQueue::new();
        split.next_queued = self.next_queued;
        let undelivered = &mut self.undelivered;
        let mut moved = Vec::new();
        let mut keep = |pending: &Pending<B>| {
            if !moves(pending.event.section()) {
                return true;
            }
            undelivered.remove(&pending.event.event);
            split.undelivered.insert(pending.event.event);
            moved.push(*pending);
            false
        };
        let deferred = self.deferred.len();
        self.deferred.retain(&mut keep);
        let moved_deferred = deferred.saturating_sub(self.deferred.len());
        self.pending.retain(|Reverse(pending)| keep(pending));
        split.pending = moved
            .drain(moved_deferred.min(moved.len())..)
            .map(Reverse)
            .collect();
        split.deferred = moved;
        split
    }

    pub fn take_section(&mut self, section: SectionPos, out: &mut Vec<QueuedEvent<B>>) {
        let undelivered = &mut self.undelivered;
        let taken = &mut self.taken;
        let mut keep = |pending: &Pending<B>| {
            if pending.event.section() != section {
                return true;
            }
            undelivered.remove(&pending.event.event);
            taken.push(*pending);
            false
        };
        self.deferred.retain(&mut keep);
        self.pending.retain(|Reverse(pending)| keep(pending));
        self.taken.sort_unstable();
        out.extend(self.taken.drain(..).map(|pending| pending.event));
    }

    pub fn len(&self) -> usize {
        self.pending.len().saturating_add(self.deferred.len())
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.deferred.is_empty()
    }

    pub fn heap_bytes(&self) -> usize {
        [
            bytes::<Reverse<Pending<B>>>(self.pending.capacity()),
            bytes::<Pending<B>>(self.deferred.capacity()),
            bytes::<Pending<B>>(self.taken.capacity()),
            table_bytes::<BlockEvent<B>>(self.undelivered.capacity()),
        ]
        .into_iter()
        .fold(0, usize::saturating_add)
    }
}

#[derive(Clone, Copy)]
enum Waiting {
    Deferred,
    Pending,
}

fn in_order<B>(mut deferred: Vec<Pending<B>>) -> Vec<Pending<B>> {
    deferred.sort_unstable();
    deferred
}

fn sorted<B>(pending: BinaryHeap<Reverse<Pending<B>>>) -> impl Iterator<Item = Pending<B>> {
    pending
        .into_sorted_vec()
        .into_iter()
        .rev()
        .map(|Reverse(pending)| pending)
}

fn merge<T, K, L, R, O>(a: L, b: R, order: O) -> impl Iterator<Item = T>
where
    K: Ord,
    L: IntoIterator<Item = T>,
    R: IntoIterator<Item = T>,
    O: Fn(&T) -> K,
{
    let mut a = a.into_iter().peekable();
    let mut b = b.into_iter().peekable();
    std::iter::from_fn(move || match (a.peek(), b.peek()) {
        (Some(x), Some(y)) if order(y) < order(x) => b.next(),
        (Some(_), _) => a.next(),
        (None, _) => b.next(),
    })
}
