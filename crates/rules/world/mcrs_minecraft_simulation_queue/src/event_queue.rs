use crate::section::{SectionOrder, section_order};
use crate::tick_queue::Queued;
use mcrs_minecraft_random_tick::SubTick;
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};
use rustc_hash::FxHashSet;
use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;
use std::fmt::Debug;
use std::hash::Hash;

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
}
