#![cfg(test)]

mod allocations;
mod ambiguity;
mod effective_state;
mod equipped;
mod fixture;
mod placement;
mod round_trip;
mod slot_changed;
mod slot_gates;
mod usage;
mod write_in_place;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
