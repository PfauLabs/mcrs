#![cfg(test)]
mod array_kinds;
mod budget;
mod declared_lengths;
mod encodings;
mod tag_roundtrip;
mod wire_bytes;
mod wire_bytes_alloc;

#[global_allocator]
static ALLOCATOR: mcrs_test_alloc::CountingAllocator = mcrs_test_alloc::CountingAllocator;
