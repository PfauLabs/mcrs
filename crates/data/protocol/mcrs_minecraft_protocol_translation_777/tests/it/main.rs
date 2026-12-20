#![cfg(test)]

#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/assets.rs"]
mod assets;
mod chunk;
mod clientbound;
mod configuration;
mod counters;
mod driver;
mod serverbound;
mod stack;
#[path = "../../../mcrs_minecraft_protocol_translation_core/tests/it/wire_names.rs"]
mod wire_names;
