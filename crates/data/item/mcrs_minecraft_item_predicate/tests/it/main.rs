#![cfg(test)]

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

mod allocation;
mod item_predicate;
