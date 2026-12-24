use bevy_ecs::resource::Resource;
use mcrs_minecraft_session::{DEFAULT_HAS_JOINED_URL, DEFAULT_PUBLIC_KEYS_URL};
use std::time::Duration;

use crate::has_joined_stage::{HasJoinedCall, session_has_joined_call};

#[derive(Resource, Clone, Debug)]
pub struct LoginSettings {
    pub prevent_proxy_connections: bool,
    pub key_rotation_period: Duration,
    pub has_joined_url: String,
    pub public_keys_url: Option<String>,
    pub max_session_calls: usize,
    pub has_joined_call: HasJoinedCall,
}

impl LoginSettings {
    #[must_use]
    pub fn services_keys_url(&self) -> Option<&str> {
        self.public_keys_url.as_deref().or_else(|| {
            (self.has_joined_url == DEFAULT_HAS_JOINED_URL).then_some(DEFAULT_PUBLIC_KEYS_URL)
        })
    }
}

impl Default for LoginSettings {
    fn default() -> Self {
        Self {
            prevent_proxy_connections: false,
            key_rotation_period: Duration::from_secs(60),
            has_joined_url: DEFAULT_HAS_JOINED_URL.to_owned(),
            public_keys_url: None,
            max_session_calls: 4,
            has_joined_call: session_has_joined_call,
        }
    }
}
