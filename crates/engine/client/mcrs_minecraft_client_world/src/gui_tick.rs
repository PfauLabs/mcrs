use bevy::prelude::*;

use mcrs_minecraft_client_player::LocalPlayerTick;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GuiTick(pub u64);

pub struct GuiTickPlugin;

impl Plugin for GuiTickPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GuiTick>()
            .add_systems(FixedUpdate, advance_gui_tick.in_set(LocalPlayerTick));
    }
}

fn advance_gui_tick(mut tick: ResMut<GuiTick>) {
    tick.0 = tick.0.saturating_add(1);
}
