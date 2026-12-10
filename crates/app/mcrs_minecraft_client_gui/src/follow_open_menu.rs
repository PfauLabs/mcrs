use bevy::prelude::*;
use bevy::window::CursorOptions;
use bevy::window::PrimaryWindow;
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_gui_menu::grab;
use mcrs_minecraft_gui_screen::ScreenStack;

use crate::container_screen::ContainerScreen;
use crate::menu_screen_kind::MenuScreenKind;
use crate::menu_screen_kind::MenuScreens;

pub(crate) fn follow_open_menu(
    stack: Res<ScreenStack>,
    player: Populated<Ref<Menus>, (With<Player>, Changed<Menus>)>,
    screens: MenuScreens,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mut commands: Commands,
) {
    let Ok(menus) = player.single() else {
        return;
    };
    let Some(open) = menus.open() else {
        return;
    };
    let shows_container = menus.iter().next() != Some(open);
    if shows_container {
        for shown in screens.iter().filter(|&shown| shown != open) {
            MenuScreenKind::close(commands.entity(shown));
        }
        commands.entity(open).try_insert(ContainerScreen);
    } else if menus.is_added() || !stack.is_empty() {
        return;
    }
    if let Ok(mut cursor) = cursor.single_mut() {
        grab(&mut cursor, !shows_container);
    }
}
