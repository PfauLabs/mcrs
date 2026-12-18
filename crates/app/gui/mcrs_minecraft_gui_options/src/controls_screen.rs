use bevy::prelude::*;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_widget::{GuiInput, Widget, WidgetKind, WidgetValue};
use mcrs_minecraft_gui_geometry::{BUTTON_HEIGHT, DONE_BUTTON_WIDTH, GuiExtent, GuiRect};
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::WorldPause;
use mcrs_minecraft_widget_kernel::{CycleButton, WidgetId};

use crate::key_binds_screen::KeyBindsScreen;
use crate::mouse_settings_screen::MouseSettingsScreen;
use crate::option_screen::{OptionInput, OptionLayout, OptionScreen};
use crate::option_sub_screen::{self, OptionList, option_sub_screen};
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_menu::{Menu, option_caption, widgets_of};
use mcrs_minecraft_gui_menu_draw::MenuLayer;

pub(crate) const MOUSE_SETTINGS: WidgetId = WidgetId(3);
pub(crate) const KEY_BINDS: WidgetId = WidgetId(4);
pub(crate) const SNEAK_MODE: WidgetId = WidgetId(5);
pub(crate) const SPRINT_MODE: WidgetId = WidgetId(6);

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(ScreenEntry, MenuLayer, WorldPause = WorldPause::Pause)]
pub struct ControlsScreen;

pub(crate) fn controls_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    options: &ClientOptions,
) -> Option<[Widget; 7]> {
    let [title, done] = option_sub_screen(
        screen,
        language,
        font,
        "controls.title",
        GuiExtent::new(DONE_BUTTON_WIDTH, BUTTON_HEIGHT),
    )?;
    let mut list = OptionList::new(screen);
    let [mouse_settings, key_binds] = list.option_row([
        Widget::new(
            MOUSE_SETTINGS,
            GuiRect::default(),
            language.get("options.mouse_settings").to_owned(),
            WidgetKind::Button,
        ),
        Widget::new(
            KEY_BINDS,
            GuiRect::default(),
            language.get("controls.keybinds").to_owned(),
            WidgetKind::Button,
        ),
    ])?;
    let [sneak_mode, sprint_mode] = list.option_row([
        Widget::new(
            SNEAK_MODE,
            GuiRect::default(),
            hold_toggle_caption(language, "key.sneak", options.toggle_sneak),
            WidgetKind::CycleButton(CycleButton::boolean(options.toggle_sneak)),
        ),
        Widget::new(
            SPRINT_MODE,
            GuiRect::default(),
            hold_toggle_caption(language, "key.sprint", options.toggle_sprint),
            WidgetKind::CycleButton(CycleButton::boolean(options.toggle_sprint)),
        ),
    ])?;
    Some([
        title,
        list.into_widget(),
        mouse_settings,
        key_binds,
        sneak_mode,
        sprint_mode,
        done,
    ])
}

fn hold_toggle_caption(language: &ClientLanguage, name_key: &str, toggle: bool) -> String {
    let mode_key = if toggle {
        "options.key.toggle"
    } else {
        "options.key.hold"
    };
    option_caption(
        language,
        "options.generic_value",
        name_key,
        language.get(mode_key),
    )
}

impl OptionScreen for ControlsScreen {
    const DONE: WidgetId = option_sub_screen::DONE;

    fn menu(layout: OptionLayout, extent: GuiExtent, input: GuiInput) -> Option<Menu> {
        let widgets = controls_screen(extent, layout.language, layout.font, layout.options)?;
        Some(Menu::new(widgets_of(extent, input, widgets)?))
    }

    fn write_option(options: &mut ClientOptions, widget: &Widget, _input: OptionInput) {
        match (widget.id(), widget.value()) {
            (SNEAK_MODE, Some(WidgetValue::Choice(_))) => {
                options.toggle_sneak = !options.toggle_sneak;
            }
            (SPRINT_MODE, Some(WidgetValue::Choice(_))) => {
                options.toggle_sprint = !options.toggle_sprint;
            }
            _ => {}
        }
    }

    fn open(widget: WidgetId, mut commands: Commands) -> bool {
        match widget {
            MOUSE_SETTINGS => commands.spawn(MouseSettingsScreen),
            KEY_BINDS => commands.spawn(KeyBindsScreen::default()),
            _ => return false,
        };
        true
    }
}
