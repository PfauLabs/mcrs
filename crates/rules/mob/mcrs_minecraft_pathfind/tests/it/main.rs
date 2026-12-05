#![cfg(test)]

mod dense_world;
mod fixture;
mod ground;
mod mob;
mod path_types;
mod search;
mod search_sweep;
mod special;

#[global_allocator]
static ALLOCATOR: mcrs_test_alloc::CountingAllocator = mcrs_test_alloc::CountingAllocator;
