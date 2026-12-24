use bevy_ecs::resource::Resource;
use mcrs_minecraft_session::{DEFAULT_HAS_JOINED_URL, DEFAULT_PUBLIC_KEYS_URL};
use std::time::Duration;

use crate::has_joined_stage::{HasJoinedCall, session_has_joined_call};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ServicesKeysSource {
    #[default]
    WithDefaultSessionServer,
    Url(String),
    Off,
}

#[derive(Resource, Clone, Debug)]
pub struct LoginSettings {
    pub prevent_proxy_connections: bool,
    pub key_rotation_period: Duration,
    pub has_joined_url: String,
    pub services_keys: ServicesKeysSource,
    pub max_session_calls: usize,
    pub has_joined_call: HasJoinedCall,
}

impl LoginSettings {
    #[must_use]
    pub fn services_keys_url(&self) -> Option<&str> {
        match &self.services_keys {
            ServicesKeysSource::WithDefaultSessionServer => {
                (self.has_joined_url == DEFAULT_HAS_JOINED_URL).then_some(DEFAULT_PUBLIC_KEYS_URL)
            }
            ServicesKeysSource::Url(url) => Some(url),
            ServicesKeysSource::Off => None,
        }
    }
}

impl Default for LoginSettings {
    fn default() -> Self {
        Self {
            prevent_proxy_connections: false,
            key_rotation_period: Duration::from_secs(60),
            has_joined_url: DEFAULT_HAS_JOINED_URL.to_owned(),
            services_keys: ServicesKeysSource::default(),
            max_session_calls: 4,
            has_joined_call: session_has_joined_call,
        }
    }
}
