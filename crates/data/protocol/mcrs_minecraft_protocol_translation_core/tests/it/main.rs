#![cfg(test)]

mod allocation;
mod assets;
mod editor;
mod layouts;
mod packet_names;
mod packets;
mod registry_keys;
mod remap;
mod reports;
mod schema;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
