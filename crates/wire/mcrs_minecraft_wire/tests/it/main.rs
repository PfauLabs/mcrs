mod allocation;
mod bounded;
mod derive;
mod hex;
mod positions;
mod primitives;
mod resource;
mod sequences;
mod strings;
mod support;
mod utf16;
mod var_int;

#[global_allocator]
static ALLOCATOR: mcrs_test_alloc::CountingAllocator = mcrs_test_alloc::CountingAllocator;
