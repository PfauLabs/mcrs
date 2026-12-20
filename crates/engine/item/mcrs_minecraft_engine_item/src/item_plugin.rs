use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_slots::SlotChanged;

use crate::Given;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemPlugin;

impl Plugin for ItemPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Given>().add_message::<SlotChanged>();
    }
}
