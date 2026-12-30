use mcrs_voxel::ColumnPos;
use rustc_hash::FxHashMap;
use std::collections::VecDeque;

#[derive(Default)]
pub(crate) struct Recency {
    stamps: FxHashMap<ColumnPos, u64>,
    order: VecDeque<(u64, ColumnPos)>,
    next: u64,
}

impl Recency {
    pub(crate) fn len(&self) -> usize {
        self.stamps.len()
    }

    pub(crate) fn insert(&mut self, col: ColumnPos) {
        self.next = self.next.wrapping_add(1);
        self.stamps.insert(col, self.next);
        self.order.push_back((self.next, col));
        self.compact();
    }

    pub(crate) fn remove(&mut self, col: ColumnPos) -> bool {
        self.stamps.remove(&col).is_some()
    }

    pub(crate) fn pop_oldest(&mut self) -> Option<ColumnPos> {
        while let Some((stamp, col)) = self.order.pop_front() {
            if self.stamps.get(&col) == Some(&stamp) {
                self.stamps.remove(&col);
                return Some(col);
            }
        }
        None
    }

    pub(crate) fn clear(&mut self) {
        self.stamps.clear();
        self.order.clear();
    }

    fn compact(&mut self) {
        if self.order.len() > self.stamps.len().saturating_mul(2).max(64) {
            let stamps = &self.stamps;
            self.order
                .retain(|(stamp, col)| stamps.get(col) == Some(stamp));
        }
    }
}
