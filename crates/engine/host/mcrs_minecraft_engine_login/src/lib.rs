#![recursion_limit = "2048"]

mod admission;
mod admission_request;
pub mod configuration;
mod has_joined_stage;
mod join_sources;
pub mod login;
mod login_clock;
mod login_settings;
mod loopback_ops;
mod online_login;
mod registry_records;
mod session_state;
mod shutdown;
mod singleplayer_profile;
mod status;

pub use configuration::ResourcePackCommandsExt;
pub use has_joined_stage::HasJoinedCall;
pub use loopback_ops::ServerProfile;
pub use session_state::{ConfigurationStep, LoginState, PendingPacks};
pub use shutdown::{ShutdownPlugin, ShutdownSignal};
pub use status::StatusPlugin;
