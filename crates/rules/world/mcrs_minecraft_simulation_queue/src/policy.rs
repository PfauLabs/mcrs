use crate::section::{SectionOrder, section_at, section_order};
use crate::tick_queue::{Collected, TickQueue};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random_tick::{GameTick, SubTick, TickKey};
use mcrs_minecraft_scheduled_tick::{TickKind, TickUrgency};
use mcrs_voxel::SectionPos;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::collections::binary_heap::PeekMut;
use std::mem::swap;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainOrder {
    pub neighbours: [Direction; 6],
    pub shapes: [Direction; 6],
}

impl ChainOrder {
    pub const VANILLA: Self = Self {
        neighbours: [
            Direction::West,
            Direction::East,
            Direction::Down,
            Direction::Up,
            Direction::North,
            Direction::South,
        ],
        shapes: [
            Direction::West,
            Direction::East,
            Direction::North,
            Direction::South,
            Direction::Down,
            Direction::Up,
        ],
    };
}

pub trait OrderingPolicy: Sync {
    fn chain_order(&self) -> ChainOrder {
        ChainOrder::VANILLA
    }

    fn collect_due<T: TickKind, E>(
        &self,
        queue: &mut TickQueue<T>,
        now: GameTick,
        budget: u32,
        eligible: E,
        scratch: &mut CollectScratch,
        out: &mut Vec<Collected<T>>,
    ) where
        E: FnMut(SectionPos) -> bool,
    {
        out.clear();
        scratch.fill(queue, now, eligible);
        let budget = usize::try_from(budget).unwrap_or(usize::MAX);
        self.order_due(queue, now, budget, scratch, out);
    }

    fn order_due<T: TickKind>(
        &self,
        queue: &mut TickQueue<T>,
        now: GameTick,
        budget: usize,
        scratch: &mut CollectScratch,
        out: &mut Vec<Collected<T>>,
    );
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SemanticOrder;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VanillaOrder;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Slot {
    key: TickKey,
    order: SectionOrder,
}

type Candidate = Reverse<(TickUrgency, SubTick, usize)>;

#[derive(Clone, Debug, Default)]
pub struct CollectScratch {
    sections: Vec<SectionPos>,
    slots: Vec<Slot>,
    heads: BinaryHeap<Reverse<Slot>>,
    runs: Vec<Range<usize>>,
    candidates: BinaryHeap<Candidate>,
}

impl CollectScratch {
    fn fill<T: TickKind, E>(&mut self, queue: &mut TickQueue<T>, now: GameTick, eligible: E)
    where
        E: FnMut(SectionPos) -> bool,
    {
        queue.due_sections(now, eligible, &mut self.sections);
        self.slots.clear();
        self.slots.extend(
            self.sections
                .iter()
                .filter_map(|&section| due_slot(queue, now, section_order(section))),
        );
    }
}

fn due_slot<T: TickKind>(queue: &TickQueue<T>, now: GameTick, order: SectionOrder) -> Option<Slot> {
    queue
        .head(section_at(order))
        .filter(|key| key.due <= now)
        .map(|key| Slot { key, order })
}

fn sink_front(mut run: &mut [Slot]) {
    while let Some((front, rest)) = run.split_first_mut() {
        let Some(next) = rest.first_mut().filter(|next| **next < *front) else {
            break;
        };
        swap(front, next);
        run = rest;
    }
}

fn merge_key(slot: &Slot) -> (TickUrgency, SubTick) {
    (slot.key.priority, slot.key.sequence)
}

impl OrderingPolicy for SemanticOrder {
    fn order_due<T: TickKind>(
        &self,
        queue: &mut TickQueue<T>,
        now: GameTick,
        budget: usize,
        scratch: &mut CollectScratch,
        out: &mut Vec<Collected<T>>,
    ) {
        let CollectScratch { slots, heads, .. } = scratch;
        heads.clear();
        heads.extend(slots.drain(..).map(Reverse));
        while out.len() < budget {
            let Some(mut head) = heads.peek_mut() else {
                break;
            };
            let Reverse(slot) = *head;
            out.extend(queue.collect_head(section_at(slot.order)));
            match due_slot(queue, now, slot.order) {
                Some(next) => *head = Reverse(next),
                None => {
                    PeekMut::pop(head);
                }
            }
        }
    }
}

impl OrderingPolicy for VanillaOrder {
    fn order_due<T: TickKind>(
        &self,
        queue: &mut TickQueue<T>,
        now: GameTick,
        budget: usize,
        scratch: &mut CollectScratch,
        out: &mut Vec<Collected<T>>,
    ) {
        let CollectScratch {
            slots,
            runs,
            candidates,
            ..
        } = scratch;
        runs.clear();
        candidates.clear();
        let column = |slot: &Slot| (slot.order.0, slot.order.1);
        slots.sort_unstable_by_key(|slot| (column(slot), slot.key, slot.order.2));
        let mut start = 0_usize;
        for chunk in slots.chunk_by(|a, b| column(a) == column(b)) {
            let end = start.saturating_add(chunk.len());
            if let Some(root) = chunk.first() {
                let (priority, sequence) = merge_key(root);
                candidates.push(Reverse((priority, sequence, runs.len())));
            }
            runs.push(start..end);
            start = end;
        }
        while out.len() < budget {
            let Some(Reverse((_, _, index))) = candidates.pop() else {
                break;
            };
            let Some(range) = runs.get_mut(index) else {
                continue;
            };
            let rival = candidates
                .peek()
                .map(|Reverse((priority, sequence, _))| (*priority, *sequence));
            while let Some(run) = slots.get_mut(range.clone()) {
                let Some(front) = run.first_mut() else {
                    break;
                };
                out.extend(queue.collect_head(section_at(front.order)));
                if let Some(slot) = due_slot(queue, now, front.order) {
                    *front = slot;
                    sink_front(run);
                } else {
                    range.start = range.start.saturating_add(1);
                }
                let Some(next) = slots.get(range.clone()).and_then(<[Slot]>::first) else {
                    break;
                };
                let (priority, sequence) = merge_key(next);
                let key = (priority, sequence);
                if out.len() >= budget || rival.is_some_and(|rival| key > rival) {
                    candidates.push(Reverse((priority, sequence, index)));
                    break;
                }
            }
        }
    }
}
