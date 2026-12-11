#![cfg(test)]

mod common;
mod hashed_stack;
mod item_stack;
mod item_template;
mod saved;
mod saved_seed;
mod shaped;
mod values;
mod views;
mod wire;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
