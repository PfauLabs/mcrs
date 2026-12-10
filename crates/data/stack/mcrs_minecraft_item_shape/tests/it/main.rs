#![cfg(test)]

mod samples;
mod saved_read;
mod value_equality;
mod wire_read;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
