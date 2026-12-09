use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};
use mcrs_minecraft_gui_scene::DebugModifier;

use crate::pause_overlay::PauseOverlay;
use mcrs_minecraft_gui_menu::MenuEvent;
use mcrs_minecraft_gui_menu::MenuEventKind;
use mcrs_minecraft_gui_menu::grab;

pub(crate) fn follow_pause_overlay(
    mut events: MessageReader<MenuEvent>,
    screens: Query<(), With<PauseOverlay>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut modifier: ResMut<DebugModifier>,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    for event in events.read() {
        if event.kind != MenuEventKind::CloseRequested || !screens.contains(event.screen) {
            continue;
        }
        if keys.pressed(KeyCode::F3) {
            modifier.set_if_neq(DebugModifier { used: true });
        }
        grab(&mut cursor, true);
        buttons.reset_all();
    }
}
