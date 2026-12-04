#![cfg(test)]

use mcrs_test_alloc::CountingAllocator;

mod allocation;
mod condition;
mod fixture;
mod host;
mod number_provider;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;
