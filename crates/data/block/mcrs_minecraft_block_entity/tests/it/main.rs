mod client_data;
mod typed_block_entity;

#[global_allocator]
static GLOBAL: mcrs_test_alloc::CountingAllocator = mcrs_test_alloc::CountingAllocator;
