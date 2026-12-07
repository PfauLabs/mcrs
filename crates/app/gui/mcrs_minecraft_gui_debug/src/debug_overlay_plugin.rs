use bevy::input::common_conditions::input_just_released;
use bevy::prelude::*;
use mcrs_minecraft_gui_scene::{DebugModifier, DebugOverlay, DebugOverlayToggle};

pub struct DebugOverlayPlugin;

impl Plugin for DebugOverlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DebugOverlay>()
            .init_resource::<DebugModifier>()
            .add_systems(
                Update,
                toggle_overlay
                    .run_if(input_just_released(KeyCode::F3))
                    .in_set(DebugOverlayToggle),
            );
    }
}

fn toggle_overlay(
    keys: Res<ButtonInput<KeyCode>>,
    mut modifier: ResMut<DebugModifier>,
    mut overlay: ResMut<DebugOverlay>,
) {
    if keys.just_released(KeyCode::F3) && !std::mem::take(&mut modifier.used) {
        **overlay = !**overlay;
    }
}
