use bevy::prelude::*;
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::accessibility_settings_screen::AccessibilitySettingsScreen;
use crate::options_screen::OptionsScreen;
use crate::title_screen::{self, SingleplayerEntry, TitleScreen};
use mcrs_minecraft_gui_menu::MenuEvent;
use mcrs_minecraft_gui_menu::MenuEventKind;

pub(crate) fn follow_title_screen(
    mut events: MessageReader<MenuEvent>,
    titles: Query<(), With<TitleScreen>>,
    singleplayer: Option<Res<SingleplayerEntry>>,
    mut exit: MessageWriter<AppExit>,
    mut commands: Commands,
) {
    for event in events.read() {
        if !titles.contains(event.screen) {
            continue;
        }
        let MenuEventKind::Widget(WidgetEvent::Activated { widget, .. }) = event.kind else {
            continue;
        };
        match widget {
            title_screen::OPTIONS => {
                commands.spawn(OptionsScreen);
            }
            title_screen::ACCESSIBILITY => {
                commands.spawn(AccessibilitySettingsScreen);
            }
            title_screen::QUIT => {
                exit.write(AppExit::Success);
            }
            title_screen::SINGLEPLAYER => {
                if let Some(entry) = &singleplayer {
                    (entry.0)(commands.reborrow());
                }
            }
            _ => {}
        }
    }
}
