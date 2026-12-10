#![recursion_limit = "2048"]

pub mod configuration;
mod has_joined_stage;
mod join_sources;
mod keep_alive;
pub mod login;
mod loopback_ops;
mod online_login;
mod session_state;
mod shutdown;
mod status;

pub use keep_alive::KeepAlivePlugin;
pub use loopback_ops::ServerProfile;
pub use online_login::HasJoinedCall;
pub use session_state::{LoginState, SessionsById, client_protocol, disconnect};
pub use shutdown::{ShutdownPlugin, ShutdownRequest, ShutdownSignal};
pub use status::StatusPlugin;
