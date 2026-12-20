#![cfg(test)]

mod allocation;
mod chunk;
mod clientbound;
mod components;
mod configuration;
mod driver;
mod hovers;
mod serverbound;
mod stack;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
