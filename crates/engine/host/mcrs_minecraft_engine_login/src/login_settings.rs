use bevy_ecs::resource::Resource;
use mcrs_minecraft_session::DEFAULT_HAS_JOINED_URL;
use std::fmt;
use std::time::Duration;

use crate::has_joined_stage::{HasJoinedCall, session_has_joined_call};

#[derive(Resource, Clone, Debug)]
pub struct LoginSettings {
    pub online_mode: bool,
    pub prevent_proxy_connections: bool,
    pub key_rotation_period: Duration,
    pub has_joined_url: String,
    pub max_session_calls: usize,
    pub has_joined_call: HasJoinedCall,
}

impl Default for LoginSettings {
    fn default() -> Self {
        Self {
            online_mode: true,
            prevent_proxy_connections: false,
            key_rotation_period: Duration::from_secs(60),
            has_joined_url: DEFAULT_HAS_JOINED_URL.to_owned(),
            max_session_calls: 4,
            has_joined_call: session_has_joined_call,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LoginConfigError {
    ForwardingWithOnlineMode,
}

impl fmt::Display for LoginConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ForwardingWithOnlineMode => {
                formatter.write_str(
                    "proxy forwarding and online mode are both on; set MCRS_ONLINE_MODE=off or MCRS_FORWARDING=off",
                )
            }
        }
    }
}

impl core::error::Error for LoginConfigError {}

impl LoginSettings {
    pub fn check_forwarding(&self, forwarding_on: bool) -> Result<(), LoginConfigError> {
        if forwarding_on && self.online_mode {
            return Err(LoginConfigError::ForwardingWithOnlineMode);
        }
        Ok(())
    }
}
