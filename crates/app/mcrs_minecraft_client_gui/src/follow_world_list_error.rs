use bevy::prelude::*;
use mcrs_minecraft_gui_menu::{MenuEvent, MenuEventKind};
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::world_list_error_screen::{self, WorldListErrorScreen};

pub(crate) fn follow_world_list_error(
    mut events: MessageReader<MenuEvent>,
    screens: Query<(), With<WorldListErrorScreen>>,
    mut commands: Commands,
) {
    for event in events.read() {
        if screens.contains(event.screen)
            && let MenuEventKind::Widget(WidgetEvent::Activated {
                widget: world_list_error_screen::CANCEL,
                ..
            }) = event.kind
        {
            commands.entity(event.screen).try_despawn();
        }
    }
}
