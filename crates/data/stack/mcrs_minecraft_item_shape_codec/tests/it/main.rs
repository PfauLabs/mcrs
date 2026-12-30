#![cfg(test)]

mod absent_fields;
mod book_and_numbers;
mod names;
mod samples;
mod saved_read;
mod wire_read;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
