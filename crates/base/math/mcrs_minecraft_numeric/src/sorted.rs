use alloc::vec::{self, Vec};
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;
use core::mem;
use core::ops::Deref;
use core::slice;

pub trait SortKey<'a, T> {
    type Key: Ord;

    fn key(item: &'a T) -> Self::Key;
}

pub struct Itself;

impl<T: Ord + Copy> SortKey<'_, T> for Itself {
    type Key = T;

    fn key(item: &T) -> T {
        *item
    }
}

pub struct SortedVec<T, K> {
    items: Vec<T>,
    order: PhantomData<fn() -> K>,
}

impl<T, K> SortedVec<T, K> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            items: Vec::new(),
            order: PhantomData,
        }
    }
}

impl<T, K: for<'a> SortKey<'a, T>> SortedVec<T, K> {
    pub fn insert(&mut self, item: T) -> bool {
        let at = self.first_not_below(&item);
        if self.items.get(at).is_some_and(|present| ordered::<T, K>(present, &item).is_eq()) {
            return false;
        }
        carry_in(&mut self.items, at, item);
        true
    }

    pub fn upsert(&mut self, item: T) -> Option<T> {
        let at = self.first_not_below(&item);
        match self.items.get_mut(at) {
            Some(present) if ordered::<T, K>(present, &item).is_eq() => Some(mem::replace(present, item)),
            _ => {
                carry_in(&mut self.items, at, item);
                None
            }
        }
    }

    pub fn insert_after_equal(&mut self, item: T) {
        let at = self
            .items
            .partition_point(|present| ordered::<T, K>(present, &item).is_le());
        carry_in(&mut self.items, at, item);
    }

    pub fn insert_before_equal(&mut self, item: T) {
        let at = self.first_not_below(&item);
        carry_in(&mut self.items, at, item);
    }

    pub fn remove<Q: Ord>(&mut self, wanted: &Q) -> Option<T>
    where
        K: for<'a> SortKey<'a, T, Key = Q>,
    {
        let at = self
            .items
            .partition_point(|present| K::key(present) < *wanted);
        let mut tail = self.items.iter_mut().skip(at);
        let hole = tail.next().filter(|present| K::key(present) == *wanted)?;
        carry_out(hole, tail);
        self.items.pop()
    }

    pub fn retain(&mut self, keep: impl FnMut(&T) -> bool) {
        self.items.retain(keep);
    }

    pub fn extract_if<F: FnMut(&mut T) -> bool>(&mut self, take: F) -> vec::ExtractIf<'_, T, F> {
        self.items.extract_if(.., take)
    }

    pub fn pop(&mut self) -> Option<T> {
        self.items.pop()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.items.capacity()
    }

    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.items
    }

    fn restore_order(&mut self) {
        if !self.items.is_sorted_by(|a, b| ordered::<T, K>(a, b).is_le()) {
            self.items.sort_unstable_by(ordered::<T, K>);
        }
    }

    fn first_not_below(&self, item: &T) -> usize {
        self.items
            .partition_point(|present| ordered::<T, K>(present, item).is_lt())
    }
}

impl<T, K> Deref for SortedVec<T, K> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.items
    }
}

impl<T, K> Default for SortedVec<T, K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone, K> Clone for SortedVec<T, K> {
    fn clone(&self) -> Self {
        Self {
            items: self.items.clone(),
            order: PhantomData,
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.items.clone_from(&source.items);
    }
}

impl<T: fmt::Debug, K> fmt::Debug for SortedVec<T, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.items.fmt(f)
    }
}

impl<T: PartialEq, K> PartialEq for SortedVec<T, K> {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl<T: Eq, K> Eq for SortedVec<T, K> {}

impl<T: Hash, K> Hash for SortedVec<T, K> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.items.hash(state);
    }
}

impl<T, K: for<'a> SortKey<'a, T>> Extend<T> for SortedVec<T, K> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        self.items.extend(items);
        self.restore_order();
    }
}

impl<T, K: for<'a> SortKey<'a, T>> FromIterator<T> for SortedVec<T, K> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        let mut sorted = Self::default();
        sorted.extend(items);
        sorted
    }
}

impl<T, K: for<'a> SortKey<'a, T>> From<Vec<T>> for SortedVec<T, K> {
    fn from(items: Vec<T>) -> Self {
        let mut sorted = Self {
            items,
            order: PhantomData,
        };
        sorted.restore_order();
        sorted
    }
}

impl<T, K> IntoIterator for SortedVec<T, K> {
    type Item = T;
    type IntoIter = vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}

impl<'a, T, K> IntoIterator for &'a SortedVec<T, K> {
    type Item = &'a T;
    type IntoIter = slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

pub fn insert_sorted_by_key<T, K: Ord>(items: &mut Vec<T>, item: T, key: impl Fn(&T) -> K) -> bool {
    let wanted = key(&item);
    let at = items.partition_point(|present| key(present) < wanted);
    if items.get(at).is_some_and(|present| key(present) == wanted) {
        return false;
    }
    carry_in(items, at, item);
    true
}

pub fn upsert_by_key<T, K: Ord>(items: &mut Vec<T>, item: T, key: impl Fn(&T) -> K) -> Option<T> {
    let wanted = key(&item);
    let at = items.partition_point(|present| key(present) < wanted);
    match items.get_mut(at) {
        Some(present) if key(present) == wanted => Some(mem::replace(present, item)),
        _ => {
            carry_in(items, at, item);
            None
        }
    }
}

pub fn insert_after_equal<T, K: Ord>(items: &mut Vec<T>, item: T, key: impl Fn(&T) -> K) {
    let wanted = key(&item);
    let at = items.partition_point(|present| key(present) <= wanted);
    carry_in(items, at, item);
}

pub fn remove_by_key<T, K: Ord>(
    items: &mut Vec<T>,
    wanted: &K,
    key: impl Fn(&T) -> K,
) -> Option<T> {
    let at = items.partition_point(|present| key(present) < *wanted);
    let mut tail = items.iter_mut().skip(at);
    let hole = tail.next().filter(|present| key(present) == *wanted)?;
    carry_out(hole, tail);
    items.pop()
}

fn ordered<T, K: for<'a> SortKey<'a, T>>(a: &T, b: &T) -> Ordering {
    K::key(a).cmp(&K::key(b))
}

fn carry_in<T>(items: &mut Vec<T>, at: usize, item: T) {
    let mut carried = item;
    for slot in items.iter_mut().skip(at) {
        mem::swap(&mut carried, slot);
    }
    items.push(carried);
}

pub(crate) fn carry_out<'a, T: 'a>(mut hole: &'a mut T, tail: impl Iterator<Item = &'a mut T>) {
    for slot in tail {
        mem::swap(hole, slot);
        hole = slot;
    }
}
