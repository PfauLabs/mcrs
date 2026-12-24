use bevy_app::{App, Plugin, Update};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_shared::{OnlineMode, PersistScope, PersistedAppExt};
use mcrs_minecraft_session::DEFAULT_PUBLIC_KEYS_URL;

use crate::chat_dimension_plugin::ChatDimensionPlugin;
use crate::chat_session::{ChatSession, SavedChatSession};
use crate::services_keys_stage::{
    ServicesKeysFetch, fetch_answered, fetch_due, receive_services_keys, request_services_keys,
};

const CHAT_SESSION_KEYS: &[&str] = &["mcrs:chat_session"];

#[derive(Debug)]
pub struct ChatPlugin {
    pub public_keys_url: String,
}

impl Default for ChatPlugin {
    fn default() -> Self {
        Self {
            public_keys_url: DEFAULT_PUBLIC_KEYS_URL.to_owned(),
        }
    }
}

impl Plugin for ChatPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.register_persisted_as::<ChatSession, SavedChatSession>(
            CHAT_SESSION_KEYS,
            PersistScope::TravelOnly,
        ) {
            tracing::error!("chat session codec not registered: {error}");
        }
        app.add_dimension_plugin(ChatDimensionPlugin);
    }

    fn finish(&self, app: &mut App) {
        let online = app.world().get_resource::<OnlineMode>();
        if online.is_some_and(|online| online.0) {
            app.insert_resource(ServicesKeysFetch::new(self.public_keys_url.clone()));
            app.add_systems(
                Update,
                (
                    request_services_keys.run_if(fetch_due),
                    receive_services_keys.run_if(fetch_answered),
                ),
            );
        }
    }
}
