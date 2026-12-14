use core::mem;

use crate::sorted::carry_out;

pub fn try_remove<T>(items: &mut Vec<T>, index: usize) -> Option<T> {
    let mut tail = items.iter_mut().skip(index);
    let hole = tail.next()?;
    carry_out(hole, tail);
    items.pop()
}

pub fn try_swap_remove<T>(items: &mut Vec<T>, index: usize) -> Option<T> {
    let last = items.pop()?;
    if let Some(slot) = items.get_mut(index) {
        return Some(mem::replace(slot, last));
    }
    if index == items.len() {
        return Some(last);
    }
    items.push(last);
    None
}

pub fn swap_remove_first<T>(items: &mut Vec<T>, mut matches: impl FnMut(&T) -> bool) -> Option<T> {
    let last = items.pop()?;
    if let Some(slot) = items.iter_mut().find(|item| matches(item)) {
        return Some(mem::replace(slot, last));
    }
    if matches(&last) {
        return Some(last);
    }
    items.push(last);
    None
}

pub fn pop_max_by_key<T, K: Ord>(items: &mut Vec<T>, mut key: impl FnMut(&T) -> K) -> Option<T> {
    let (last, rest) = items.split_last_mut()?;
    let mut best = key(last);
    for item in rest.iter_mut().rev() {
        let candidate = key(item);
        if candidate > best {
            mem::swap(item, last);
            best = candidate;
        }
    }
    items.pop()
}
