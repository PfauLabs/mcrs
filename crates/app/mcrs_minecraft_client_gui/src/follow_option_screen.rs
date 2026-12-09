use bevy::prelude::*;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_widget::WidgetEvent;
use mcrs_minecraft_gui_scene::GuiSize;

use crate::max_gui_scale::max_gui_scale;
use crate::option_screen::{OptionInput, OptionScreen};
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::MenuEvent;
use mcrs_minecraft_gui_menu::MenuEventKind;
use mcrs_minecraft_gui_menu::modifiers;

pub(crate) fn follow_option_screen<K: OptionScreen>(
    mut events: MessageReader<MenuEvent>,
    mut screens: Query<&mut Menu, With<K>>,
    mut options: ResMut<ClientOptions>,
    keys: Res<ButtonInput<KeyCode>>,
    size: Res<GuiSize>,
    mut commands: Commands,
    mut changes: Local<Vec<WidgetEvent>>,
) {
    let input = OptionInput {
        max_gui_scale: max_gui_scale(&size),
        modifiers: modifiers(&keys),
    };
    let mut next = *options;
    for event in events.read() {
        let Ok(mut menu) = screens.get_mut(event.screen) else {
            continue;
        };
        let leaves = match event.kind {
            MenuEventKind::Widget(change @ WidgetEvent::ValueChanged { .. }) => {
                changes.push(change);
                false
            }
            MenuEventKind::Widget(WidgetEvent::Activated { widget, .. }) if widget == K::DONE => {
                commands.entity(event.screen).try_despawn();
                true
            }
            MenuEventKind::Widget(WidgetEvent::Activated { widget, .. }) => {
                K::open(widget, commands.reborrow())
            }
            MenuEventKind::CloseRequested => true,
            MenuEventKind::Widget(_) | MenuEventKind::Confirmed => false,
            _ => false,
        };
        if leaves {
            menu.widgets.apply_deferred(u64::MAX, &mut changes);
        }
        for change in changes.drain(..) {
            let WidgetEvent::ValueChanged { widget } = change else {
                continue;
            };
            if let Some(widget) = menu.widgets.get(widget) {
                K::write_option(&mut next, widget, input);
            }
        }
    }
    options.set_if_neq(next);
}
