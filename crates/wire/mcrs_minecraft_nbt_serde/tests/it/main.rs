#![cfg(test)]
mod budget;
mod declared_lengths;
mod depth;
mod exact;
mod gzip;
mod mapping_read;
mod mapping_write;
mod network_read;
mod numbers;
mod parity;
mod random_trees;
mod result_types;
mod support;
mod write_alloc;

#[global_allocator]
static ALLOCATOR: mcrs_test_alloc::CountingAllocator = mcrs_test_alloc::CountingAllocator;
