#![cfg(test)]

#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/assets.rs"]
mod assets;
mod chunk;
mod clientbound;
mod configuration;
mod counters;
mod driver;
#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/registry_keys.rs"]
mod registry_keys;
mod serverbound;
mod stack;
