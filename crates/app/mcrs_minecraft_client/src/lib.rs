#![cfg_attr(
    target_family = "wasm",
    expect(
        clippy::expect_used,
        reason = "an application has no caller to return an error to"
    )
)]
#![recursion_limit = "256"]

mod client_plugins;
mod client_terrain_plugin;
pub mod config;
#[cfg(all(feature = "control", not(target_family = "wasm")))]
pub mod control;
#[cfg(not(target_family = "wasm"))]
pub mod game_directory;
pub mod hand_keys_plugin;
pub mod input;
pub mod options;
pub mod vanilla;
#[cfg(target_family = "wasm")]
pub mod web;
#[cfg(not(target_family = "wasm"))]
pub mod window_options;

pub use client_plugins::ClientPlugins;
pub use client_terrain_plugin::{ClientTerrainPlugin, CullKeys};
