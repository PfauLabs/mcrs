#![cfg(test)]

mod common;
mod field_reads;
mod hashed_stack;
mod item_stack;
mod plain_golden;
mod predicate_golden;
mod random_round_trip;
mod recorded_golden;
mod saved;
mod saved_seed;
mod shaped;
mod values;
mod views;
mod wire;
mod wire_frame;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
