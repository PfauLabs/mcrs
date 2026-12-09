#![cfg(test)]

mod allocations;
mod equipped;
mod fixture;
mod request;
mod request_check;
mod slot_changed;
mod slot_policy;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
