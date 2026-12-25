use alloc::collections::BinaryHeap;
use alloc::vec::Vec;
use core::mem;

use mcrs_minecraft_entity_key::EntityId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Candidate {
    squared_bits: u64,
    pub(crate) subject: EntityId,
}

impl Candidate {
    pub(crate) fn new(squared: f64, subject: EntityId) -> Self {
        Self {
            squared_bits: squared.to_bits(),
            subject,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Nearest {
    limit: usize,
    farthest_first: BinaryHeap<Candidate>,
    ranked: Vec<Candidate>,
    offered: usize,
}

impl Nearest {
    pub(crate) fn restart(&mut self, limit: usize) {
        self.limit = limit;
        self.offered = 0;
        self.ranked.clear();
        self.farthest_first = BinaryHeap::from(mem::take(&mut self.ranked));
    }

    pub(crate) fn offer(&mut self, squared: f64, subject: EntityId) {
        self.offered = self.offered.saturating_add(1);
        let candidate = Candidate::new(squared, subject);
        if self.farthest_first.len() < self.limit {
            self.farthest_first.push(candidate);
        } else if let Some(mut farthest) = self.farthest_first.peek_mut()
            && candidate < *farthest
        {
            *farthest = candidate;
        }
    }

    pub(crate) fn offered(&self) -> usize {
        self.offered
    }

    pub(crate) fn is_settled_within(&self, squared: f64) -> bool {
        self.farthest_first.len() >= self.limit
            && (self.farthest_first.peek())
                .is_some_and(|farthest| f64::from_bits(farthest.squared_bits) < squared)
    }

    pub(crate) fn rank(&mut self) -> &[Candidate] {
        self.ranked = mem::take(&mut self.farthest_first).into_vec();
        self.ranked.sort_unstable();
        &self.ranked
    }

    pub(crate) fn ranked(&self) -> &[Candidate] {
        &self.ranked
    }
}
