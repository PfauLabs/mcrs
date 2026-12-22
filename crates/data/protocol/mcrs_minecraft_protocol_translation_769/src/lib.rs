#![no_std]

extern crate alloc;
extern crate std;

mod body;
mod chat;
mod chunk;
mod clientbound;
mod commands;
mod configuration;
mod creaking_heart;
mod data;
mod hidden_default;
mod hop;
mod spawner;
mod stack;
mod state;
mod teams;
mod tooltip;
mod trim_item;

pub use hop::HOP;
pub use state::State;
