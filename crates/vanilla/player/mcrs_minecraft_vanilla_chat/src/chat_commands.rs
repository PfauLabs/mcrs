use bevy_app::{App, Plugin};
use mcrs_minecraft_command_effects::{AppCommandsExt, Worlds};

use crate::chat_event::{ChatEvent, send};
use crate::{broadcast, msg};

pub struct ChatCommandsPlugin;

impl Plugin for ChatCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_command_effect(|worlds: &mut Worlds<'_>, message: ChatEvent| {
            send(worlds.world_mut(), message);
        });
        broadcast::add(app);
        msg::add(app);
    }
}
