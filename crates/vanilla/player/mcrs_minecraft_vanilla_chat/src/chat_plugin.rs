use bevy_app::{App, Plugin};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_shared::{PersistScope, PersistedAppExt};

use crate::chat_dimension_plugin::ChatDimensionPlugin;
use crate::chat_session::ChatSession;

const CHAT_SESSION_KEYS: &[&str] = &["mcrs:chat_session"];

#[derive(Debug)]
pub struct ChatPlugin;

impl Plugin for ChatPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) =
            app.register_persisted::<ChatSession>(CHAT_SESSION_KEYS, PersistScope::TravelOnly)
        {
            tracing::error!("chat session codec not registered: {error}");
        }
        app.add_dimension_plugin(ChatDimensionPlugin);
    }
}
