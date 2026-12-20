#![cfg(test)]

mod allocation;
mod assets;
mod editor;
mod layouts;
mod packets;
mod remap;
mod reports;
mod schema;
mod wire_names;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
