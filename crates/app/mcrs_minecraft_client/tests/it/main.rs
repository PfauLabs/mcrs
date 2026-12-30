#![cfg(test)]
#![cfg_attr(windows, feature(windows_unix_domain_sockets))]
mod boot;
#[cfg(all(feature = "singleplayer", not(target_family = "wasm")))]
mod control;
mod input;
#[cfg(feature = "singleplayer")]
mod local_server;
#[cfg(feature = "singleplayer")]
mod local_world;
#[cfg(feature = "singleplayer")]
mod menus;
#[cfg(not(target_family = "wasm"))]
mod offscreen;
mod session;
mod sky;
#[cfg(feature = "singleplayer")]
mod stacks;
#[cfg(feature = "singleplayer")]
mod world_pause;
