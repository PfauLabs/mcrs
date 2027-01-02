#![cfg(test)]
mod events;
mod tick_model;
mod ticks;

#[global_allocator]
static ALLOCATOR: mcrs_test_alloc::CountingAllocator = mcrs_test_alloc::CountingAllocator;
