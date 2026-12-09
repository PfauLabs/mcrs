#![cfg(test)]

mod common;
mod hashed_stack;
mod item_stack;
mod saved;
mod shaped;
mod wire;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
