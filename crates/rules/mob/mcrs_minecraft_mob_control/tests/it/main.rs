mod acceptance;
mod controls;
mod fixture;
mod follower;
mod navigation;

#[global_allocator]
static ALLOCATOR: mcrs_test_alloc::CountingAllocator = mcrs_test_alloc::CountingAllocator;
