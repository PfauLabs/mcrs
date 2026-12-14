use alloc::vec::Vec;
use core::mem;

use crate::sorted::carry_out;

pub fn try_remove<T>(items: &mut Vec<T>, index: usize) -> Option<T> {
    let mut tail = items.iter_mut().skip(index);
    let hole = tail.next()?;
    carry_out(hole, tail);
    items.pop()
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
