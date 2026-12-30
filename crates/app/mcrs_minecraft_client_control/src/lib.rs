#![cfg_attr(windows, feature(windows_unix_domain_sockets))]

mod chord;
#[cfg(not(target_family = "wasm"))]
mod control;
#[cfg(not(target_family = "wasm"))]
mod control_plugin;
#[cfg(not(target_family = "wasm"))]
mod controlled_client;
#[cfg(not(target_family = "wasm"))]
mod input_script;
mod key_name;
mod reply;
mod request;

pub use chord::Chord;
#[cfg(not(target_family = "wasm"))]
pub use control::Control;
#[cfg(not(target_family = "wasm"))]
pub use control_plugin::ControlPlugin;
#[cfg(not(target_family = "wasm"))]
pub use controlled_client::{GuiScale, Meshed};
pub use reply::BlockState;
pub use reply::CursorGrab;
pub use reply::EntityState;
pub use reply::Meshing;
pub use reply::OpenScreen;
pub use reply::PlayerState;
pub use reply::Ready;
pub use reply::Reply;
pub use reply::ScreenState;
pub use reply::Target;
pub use request::ClickModifier;
pub use request::Request;
pub use request::RequestError;
