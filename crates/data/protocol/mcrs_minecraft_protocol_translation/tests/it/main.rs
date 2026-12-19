#![cfg(test)]

mod allocation;
#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/assets.rs"]
mod assets;
mod capture;
mod chain;
mod copies;
mod manifest;
#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/packet_names.rs"]
mod packet_names;
mod pipeline;
mod selector;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
