#![cfg(test)]

mod allocation;
#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/assets.rs"]
mod assets;
mod capture;
mod capture_file;
mod chain;
mod copies;
mod manifest;
mod pipeline;
mod prepared;
mod resource_packs;
mod selector;
mod shared_form;
#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/wire_names.rs"]
mod wire_names;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
