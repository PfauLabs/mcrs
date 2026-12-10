use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};
use mcrs_minecraft_network::client::LeaveRequest;
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::pause_screen::{self, PauseScreen};
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::MenuEvent;
use mcrs_minecraft_gui_menu::MenuEventKind;
use mcrs_minecraft_gui_menu::grab;
use mcrs_minecraft_gui_options::OptionsScreen;

pub(crate) fn follow_pause_screen(
    mut events: MessageReader<MenuEvent>,
    mut screens: Query<&mut Menu, With<PauseScreen>>,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut leave: MessageWriter<LeaveRequest>,
    mut commands: Commands,
) {
    for event in events.read() {
        let Ok(mut menu) = screens.get_mut(event.screen) else {
            continue;
        };
        let MenuEventKind::Widget(WidgetEvent::Activated { widget, .. }) = event.kind else {
            if event.kind == MenuEventKind::CloseRequested {
                grab(&mut cursor, true);
                buttons.reset_all();
            }
            continue;
        };
        match widget {
            pause_screen::BACK_TO_GAME => {
                commands.entity(event.screen).try_despawn();
                grab(&mut cursor, true);
                buttons.reset_all();
            }
            pause_screen::OPTIONS => {
                commands.spawn(OptionsScreen);
            }
            pause_screen::LAST => {
                if let Some(last) = menu.widgets.get_mut(widget) {
                    last.active = false;
                }
                leave.write(LeaveRequest);
            }
            _ => {}
        }
    }
}
