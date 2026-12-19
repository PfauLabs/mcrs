#![cfg(test)]

mod chunk;
mod clientbound;
mod configuration;
mod entity;
mod harness;
mod items;
mod npc;
mod saved;
mod serverbound;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
