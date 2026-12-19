#![cfg(test)]

mod block_predicates;
mod value_equality;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
