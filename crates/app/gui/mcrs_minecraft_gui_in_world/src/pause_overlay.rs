use bevy::ecs::system::SystemParamItem;
use bevy::prelude::*;
use mcrs_minecraft_client_widget::Widget;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_font::Font;
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_screen::Backdrop;
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::WorldPause;
use mcrs_minecraft_widget_kernel::WidgetId;

use mcrs_minecraft_gui_menu::{WidgetScreen, centred_line};
use mcrs_minecraft_gui_menu_draw::MenuLayer;

pub(crate) const TITLE: WidgetId = WidgetId(0);

const TITLE_TOP: i32 = 10;

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(
    ScreenEntry,
    MenuLayer,
    Backdrop = Backdrop::None,
    WorldPause = WorldPause::Pause
)]
pub(crate) struct PauseOverlay;

pub(crate) fn pause_overlay(screen: GuiExtent, language: &ClientLanguage, font: &Font) -> Widget {
    let title = language.get("menu.paused").to_owned();
    centred_line(TITLE, TITLE_TOP, title, screen, font)
}

impl WidgetScreen for PauseOverlay {
    type Source = ();

    fn build_widgets(
        &self,
        extent: GuiExtent,
        language: &ClientLanguage,
        font: &Font,
        _source: &SystemParamItem<'_, '_, Self::Source>,
    ) -> Option<impl IntoIterator<Item = Widget>> {
        Some([pause_overlay(extent, language, font)])
    }
}
