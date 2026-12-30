use bevy::prelude::*;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_widget::{GuiInput, Widget, WidgetKind};
use mcrs_minecraft_gui_geometry::{BUTTON_HEIGHT, DONE_BUTTON_WIDTH, GuiExtent, GuiRect};
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::WorldPause;
use mcrs_minecraft_widget_kernel::WidgetId;

use crate::mouse_settings_screen::MouseSettingsScreen;
use crate::option_screen::{OptionLayout, OptionScreen};
use crate::option_sub_screen::{self, OptionList, option_sub_screen};
use crate::option_toggle::OptionToggle;
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::widgets_of;
use mcrs_minecraft_gui_menu_draw::MenuLayer;

pub(crate) const MOUSE_SETTINGS: WidgetId = WidgetId(3);
pub(crate) const OPERATOR_ITEMS_TAB: WidgetId = WidgetId(4);

const TOGGLES: [OptionToggle; 1] = [OptionToggle::new(
    OPERATOR_ITEMS_TAB,
    "options.operatorItemsTab",
    |options| &mut options.operator_items_tab,
)];

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(ScreenEntry, MenuLayer, WorldPause = WorldPause::Pause)]
pub(crate) struct ControlsScreen;

pub(crate) fn controls_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    options: &ClientOptions,
) -> Option<[Widget; 5]> {
    let [title, done] = option_sub_screen(
        screen,
        language,
        font,
        "controls.title",
        GuiExtent::new(DONE_BUTTON_WIDTH, BUTTON_HEIGHT),
    )?;
    let mut list = OptionList::new(screen);
    let [mouse_settings] = list.option_row([Widget::new(
        MOUSE_SETTINGS,
        GuiRect::default(),
        language.get("options.mouse_settings").to_owned(),
        WidgetKind::Button,
    )])?;
    let [operator_items_tab] =
        list.option_row(TOGGLES.map(|toggle| toggle.button(language, options)))?;
    Some([
        title,
        list.into_widget(),
        mouse_settings,
        operator_items_tab,
        done,
    ])
}

impl OptionScreen for ControlsScreen {
    const DONE: WidgetId = option_sub_screen::DONE;
    const TOGGLES: &'static [OptionToggle] = &TOGGLES;

    fn menu(layout: OptionLayout, extent: GuiExtent, input: GuiInput) -> Option<Menu> {
        let widgets = controls_screen(extent, layout.language, layout.font, layout.options)?;
        Some(Menu::new(widgets_of(extent, input, widgets)?))
    }

    fn open(widget: WidgetId, mut commands: Commands) -> bool {
        if widget != MOUSE_SETTINGS {
            return false;
        }
        commands.spawn(MouseSettingsScreen);
        true
    }
}
