use bevy_app::{App, Plugin};
use mcrs_minecraft_command_effects::{AppCommandsExt, report_registration};

use crate::{broadcast, command_chat, msg};

pub struct ChatCommandsPlugin;

impl Plugin for ChatCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_command_effect(command_chat::apply);
        report_registration("say", app.add_command(broadcast::build, broadcast::run));
        report_registration("msg", app.add_command(msg::build, msg::run));
    }
}
