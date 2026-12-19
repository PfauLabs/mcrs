#![cfg(test)]

#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/assets.rs"]
mod assets;
mod manifest;
#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/packet_names.rs"]
mod packet_names;
mod selector;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
