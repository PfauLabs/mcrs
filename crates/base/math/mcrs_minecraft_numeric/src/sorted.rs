use core::cmp::Ordering;
use core::mem;
use std::collections::VecDeque;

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

pub fn upsert_by<T>(
    items: &mut Vec<T>,
    item: T,
    compare: impl Fn(&T, &T) -> Ordering,
) -> Option<T> {
    let at = items.partition_point(|present| compare(present, &item) == Ordering::Less);
    match items.get_mut(at) {
        Some(present) if compare(present, &item) == Ordering::Equal => {
            Some(mem::replace(present, item))
        }
        _ => {
            carry_in(items, at, item);
            None
        }
    }
}

pub fn insert_after_equal_deque<T, K: Ord>(
    items: &mut VecDeque<T>,
    item: T,
    key: impl Fn(&T) -> K,
) {
    let wanted = key(&item);
    let at = items.partition_point(|present| key(present) <= wanted);
    let mut carried = item;
    for slot in items.iter_mut().skip(at) {
        mem::swap(&mut carried, slot);
    }
    items.push_back(carried);
}

pub fn insert_before_equal_deque<T, K: Ord>(
    items: &mut VecDeque<T>,
    item: T,
    key: impl Fn(&T) -> K,
) {
    let wanted = key(&item);
    let at = items.partition_point(|present| key(present) < wanted);
    let mut carried = item;
    for slot in items.iter_mut().skip(at) {
        mem::swap(&mut carried, slot);
    }
    items.push_back(carried);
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
