use std::path::PathBuf;

use bevy::prelude::*;
use mcrs_minecraft_chat_client::{ChatScreen, History};
use mcrs_minecraft_client_connection::{ClientNetworkSystems, ConnectionEnded};

use crate::chat::{
    Chat, ChatMessage, CommandTree, OnlinePlayers, clear_session_chat, log_messages,
    request_suggestions,
};
use crate::chat_history::{self, CommandHistoryFile};
use crate::chat_packets;
use mcrs_minecraft_client_session::{SessionSet, session_boundary};

pub struct ClientChatPlugin {
    pub command_history: Option<PathBuf>,
}

impl Plugin for ClientChatPlugin {
    fn build(&self, app: &mut App) {
        let mut chat = Chat::default();
        if let Some(path) = &self.command_history {
            match std::fs::read_to_string(path) {
                Ok(file) => chat.history = History::from_command_file(&file),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    warn!(path = %path.display(), "cannot read the command history: {error}");
                }
            }
            app.insert_resource(CommandHistoryFile::new(path.clone()));
        }
        app.insert_resource(chat)
            .init_resource::<CommandTree>()
            .init_resource::<OnlinePlayers>()
            .add_message::<ChatMessage>()
            .add_message::<ConnectionEnded>()
            .add_systems(
                Update,
                clear_session_chat
                    .in_set(SessionSet::Clear)
                    .run_if(session_boundary),
            )
            .add_systems(
                Update,
                chat_history::finish_history_write.run_if(chat_history::history_writing),
            )
            .add_systems(
                Update,
                (
                    log_messages
                        .before(SessionSet::Clear)
                        .run_if(on_message::<ChatMessage>),
                    request_suggestions.run_if(any_match_filter::<Changed<ChatScreen>>),
                )
                    .after(ClientNetworkSystems::Receive)
                    .before(ClientNetworkSystems::Flush),
            )
            .add_observer(chat_packets::on_commands)
            .add_observer(chat_packets::on_suggestions)
            .add_observer(chat_packets::on_system_chat)
            .add_observer(chat_packets::on_player_chat)
            .add_observer(chat_packets::on_disguised_chat)
            .add_observer(chat_packets::on_action_bar)
            .add_observer(chat_packets::on_custom_completions)
            .add_observer(chat_packets::on_player_info_update)
            .add_observer(chat_packets::on_player_info_remove);
    }
}
