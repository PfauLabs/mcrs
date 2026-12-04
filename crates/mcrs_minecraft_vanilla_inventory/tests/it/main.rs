#![cfg(test)]

mod capture;
mod commands;
mod drops;
mod fixture;
mod player_file;
#[cfg(not(miri))]
mod player_item_file;
mod server;
mod slot_policy;
mod swing;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
