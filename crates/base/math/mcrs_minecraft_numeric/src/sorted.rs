use alloc::vec::{self, Vec};
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;
use core::mem;
use core::ops::Deref;
use core::slice;

use crate::capacity::kept_capacity;

pub trait SortKey<'a, T> {
    type Key: Ord;

    fn key(item: &'a T) -> Self::Key;
}

pub trait SortValue<T> {
    type Value;

    fn value_mut(item: &mut T) -> &mut Self::Value;
}

pub struct Itself;

impl<T: Ord + Copy> SortKey<'_, T> for Itself {
    type Key = T;

    fn key(item: &T) -> T {
        *item
    }
}

pub struct ByFirst;

impl<A: Ord + Copy, B> SortKey<'_, (A, B)> for ByFirst {
    type Key = A;

    fn key(item: &(A, B)) -> A {
        item.0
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnEqual {
    Keep,
    Replace,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inserted<T> {
    Added,
    Kept { item: T, at: usize },
    Replaced(T),
}

impl<T, K: for<'a> SortKey<'a, T>> SortedVec<T, K> {
    pub fn insert(&mut self, item: T, on_equal: OnEqual) -> Inserted<T> {
        self.place(item, on_equal, |_| {})
    }

    pub fn insert_exact(&mut self, item: T, on_equal: OnEqual) -> Inserted<T> {
        self.place(item, on_equal, |items| items.reserve_exact(1))
    }

    fn place(&mut self, item: T, on_equal: OnEqual, grow: fn(&mut Vec<T>)) -> Inserted<T> {
        let at = match on_equal {
            OnEqual::After => self
                .items
                .partition_point(|present| ordered::<T, K>(present, &item).is_le()),
            OnEqual::Keep | OnEqual::Replace => self
                .items
                .partition_point(|present| ordered::<T, K>(present, &item).is_lt()),
        };
        let equal = self
            .items
            .get_mut(at)
            .filter(|present| ordered::<T, K>(present, &item).is_eq());
        match (on_equal, equal) {
            (OnEqual::Keep, Some(_)) => return Inserted::Kept { item, at },
            (OnEqual::Replace, Some(present)) => {
                return Inserted::Replaced(mem::replace(present, item));
            }
            _ => {}
        }
        grow(&mut self.items);
        carry_in(&mut self.items, at, item);
        Inserted::Added
    }

    pub fn find<Q: Ord>(&self, wanted: &Q) -> Option<&T>
    where
        K: for<'a> SortKey<'a, T, Key = Q>,
    {
        let at = self
            .items
            .partition_point(|present| K::key(present) < *wanted);
        (self.items.get(at)).filter(|present| K::key(present) == *wanted)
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

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn release_spare(&mut self) {
        let kept = kept_capacity(self.items.len(), self.items.capacity());
        self.items.shrink_to(kept);
    }

    pub fn value_mut(&mut self, at: usize) -> Option<&mut K::Value>
    where
        K: SortValue<T>,
    {
        self.items.get_mut(at).map(K::value_mut)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut K::Value>
    where
        K: SortValue<T>,
    {
        self.items.iter_mut().map(K::value_mut)
    }

    fn restore_order(&mut self) {
        if !self
            .items
            .is_sorted_by(|a, b| ordered::<T, K>(a, b).is_le())
        {
            self.items.sort_unstable_by(ordered::<T, K>);
        }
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

fn carry_out<'a, T: 'a>(mut hole: &'a mut T, tail: impl Iterator<Item = &'a mut T>) {
    for slot in tail {
        mem::swap(hole, slot);
        hole = slot;
    }
}
