#![cfg(test)]

mod allocation;
#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/assets.rs"]
mod assets;
mod capture;
mod capture_file;
mod chain;
mod copies;
mod known_names;
mod land_mobs;
mod manifest;
mod nbt_sets;
mod pipeline;
mod prepared;
mod selector;
mod shared_form;
mod short_tags;
mod unknown_names;
#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/wire_names.rs"]
mod wire_names;

use mcrs_test_alloc::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;
