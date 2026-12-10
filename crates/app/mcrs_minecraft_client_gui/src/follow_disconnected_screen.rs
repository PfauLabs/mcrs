use bevy::prelude::*;
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::disconnected_screen::{self, DisconnectedScreen};
use mcrs_minecraft_gui_menu::MenuEvent;
use mcrs_minecraft_gui_menu::MenuEventKind;

pub(crate) fn follow_disconnected_screen(
    mut events: MessageReader<MenuEvent>,
    screens: Query<(), With<DisconnectedScreen>>,
    mut commands: Commands,
) {
    for event in events.read() {
        if screens.contains(event.screen)
            && let MenuEventKind::Widget(WidgetEvent::Activated {
                widget: disconnected_screen::BACK,
                ..
            }) = event.kind
        {
            commands.entity(event.screen).try_despawn();
        }
    }
}
