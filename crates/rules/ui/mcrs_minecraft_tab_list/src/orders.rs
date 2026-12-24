use alloc::vec::Vec;
use core::ops::Range;

use hashbrown::HashMap;
use uuid::Uuid;

use crate::content::PlaceId;

const GAP: i64 = 1 << 16;
const ROOM: i64 = 1 << 8;
const ABOVE_ALL: i64 = i32::MAX as i64 + 1;
const BELOW_ALL: i64 = i32::MIN as i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Text(PlaceId),
    Players {
        place: PlaceId,
        order: i32,
        run: usize,
    },
    Made {
        place: PlaceId,
        player: Uuid,
    },
    Blank {
        column: usize,
        row: usize,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    pub(crate) key: Key,
    pub(crate) rows: usize,
    pub(crate) order: i32,
}

impl Slot {
    pub(crate) const fn new(key: Key, rows: usize) -> Self {
        Self {
            key,
            rows,
            order: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Chain {
    rows: usize,
    link: usize,
}

#[derive(Clone, Copy, Debug)]
struct Link {
    slot: usize,
    order: i32,
    above: Option<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct OrderScratch {
    orders: Vec<Option<i32>>,
    held: HashMap<Key, usize>,
    chains: Vec<Option<Chain>>,
    links: Vec<Link>,
}

impl OrderScratch {
    pub(crate) fn assign(&mut self, held: &[Slot], wanted: &mut [Slot]) {
        self.orders.clear();
        self.orders.resize(wanted.len(), None);
        let same = |(held, wanted): &(&Slot, &Slot)| held.key == wanted.key;
        let head = held.iter().zip(&*wanted).take_while(same).count();
        let tail = held
            .iter()
            .skip(head)
            .rev()
            .zip(wanted.iter().skip(head).rev())
            .take_while(same)
            .count();
        for (order, slot) in self.orders.iter_mut().zip(held).take(head) {
            *order = Some(slot.order);
        }
        for (order, slot) in self
            .orders
            .iter_mut()
            .rev()
            .zip(held.iter().rev())
            .take(tail)
        {
            *order = Some(slot.order);
        }
        self.keep_longest_chain(
            held.get(head..held.len() - tail).unwrap_or_default(),
            wanted.get(head..wanted.len() - tail).unwrap_or_default(),
            head,
        );
        self.fill(wanted);
        for (slot, order) in wanted.iter_mut().zip(&self.orders) {
            slot.order = order.unwrap_or(slot.order);
        }
    }

    fn keep_longest_chain(&mut self, held: &[Slot], wanted: &[Slot], start: usize) {
        if held.is_empty() || wanted.is_empty() {
            return;
        }
        self.held.clear();
        self.held
            .extend(held.iter().enumerate().map(|(at, slot)| (slot.key, at)));
        self.chains.clear();
        self.chains.resize(held.len(), None);
        self.links.clear();
        let mut longest = None;
        for (slot, wanted) in wanted.iter().enumerate() {
            let Some((&at, held)) = self
                .held
                .get(&wanted.key)
                .and_then(|at| Some((at, held.get(*at)?)))
            else {
                continue;
            };
            let above = longest_above(&self.chains, at);
            let chain = Chain {
                rows: above.map_or(0, |chain| chain.rows) + wanted.rows,
                link: self.links.len(),
            };
            self.links.push(Link {
                slot: start + slot,
                order: held.order,
                above: above.map(|chain| chain.link),
            });
            record(&mut self.chains, at, chain);
            longest = longest.max(Some(chain));
        }
        let mut next = longest.map(|chain| chain.link);
        while let Some(link) = next.and_then(|link| self.links.get(link)) {
            if let Some(order) = self.orders.get_mut(link.slot) {
                *order = Some(link.order);
            }
            next = link.above;
        }
    }

    fn fill(&mut self, slots: &[Slot]) {
        let mut from = 0;
        while let Some(start) = self.next(from, Option::is_none) {
            let end = self.next(start, Option::is_some).unwrap_or(slots.len());
            let window = self.widen(slots, start..end);
            from = window.end;
            self.spread(window);
        }
    }

    fn next(&self, from: usize, wanted: impl Fn(&Option<i32>) -> bool) -> Option<usize> {
        let ahead = self.orders.get(from..)?.iter().position(wanted)?;
        Some(from + ahead)
    }

    fn above(&self, window: &Range<usize>) -> Option<i64> {
        let slot = window.start.checked_sub(1)?;
        self.orders.get(slot).copied().flatten().map(i64::from)
    }

    fn below(&self, window: &Range<usize>) -> Option<i64> {
        let order = self.orders.get(window.end).copied().flatten();
        order.map(i64::from)
    }

    fn step(&self, window: &Range<usize>) -> i64 {
        let above = self.above(window).unwrap_or(ABOVE_ALL);
        let below = self.below(window).unwrap_or(BELOW_ALL);
        (above - below) / (window.len() as i64 + 1)
    }

    fn widen(&self, slots: &[Slot], mut window: Range<usize>) -> Range<usize> {
        if self.step(&window) >= 1 {
            return window;
        }
        let rows =
            |slot: Option<usize>| slot.and_then(|slot| slots.get(slot)).map(|slot| slot.rows);
        let (mut moved_above, mut moved_below) = (0, 0);
        while self.step(&window) < ROOM {
            let above = rows(window.start.checked_sub(1)).map(|rows| moved_above + rows);
            let below = rows(Some(window.end)).map(|rows| moved_below + rows);
            match (above, below) {
                (Some(above), below) if below.is_none_or(|below| above <= below) => {
                    moved_above = above;
                    window.start -= 1;
                }
                (_, Some(below)) => {
                    moved_below = below;
                    window.end = self
                        .next(window.end + 1, Option::is_some)
                        .unwrap_or(slots.len());
                }
                _ => break,
            }
        }
        window
    }

    fn spread(&mut self, window: Range<usize>) {
        let even = self.step(&window);
        let step = even.min(GAP);
        let count = window.len() as i64;
        let (top, step) = match (self.above(&window), self.below(&window)) {
            (Some(above), Some(_)) => (above - even, even),
            (Some(above), None) => (above - step, step),
            (None, Some(below)) => (below + step * count, step),
            (None, None) => (step * (count - 1) / 2, step),
        };
        let orders = self.orders.get_mut(window).unwrap_or_default();
        for (order, row) in orders.iter_mut().zip(0..) {
            *order = i32::try_from(top - step * row).ok();
        }
    }
}

fn longest_above(chains: &[Option<Chain>], at: usize) -> Option<Chain> {
    let mut longest = None;
    let mut end = at;
    while let Some(chain) = end.checked_sub(1).and_then(|last| chains.get(last)) {
        longest = longest.max(*chain);
        end &= end - 1;
    }
    longest
}

fn record(chains: &mut [Option<Chain>], at: usize, chain: Chain) {
    let mut end = at + 1;
    while let Some(longest) = chains.get_mut(end - 1) {
        *longest = (*longest).max(Some(chain));
        end += end.isolate_lowest_one();
    }
}
