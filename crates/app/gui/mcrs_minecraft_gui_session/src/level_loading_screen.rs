use bevy::ecs::system::SystemParamItem;
use bevy::prelude::Component;
use mcrs_minecraft_client_widget::Widget;
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_widget_kernel::WidgetId;

use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_font::Font;
use mcrs_minecraft_gui_screen::Backdrop;
use mcrs_minecraft_gui_screen::EscapeRule;
use mcrs_minecraft_gui_screen::HidesHud;
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::ScreenReplace;

use mcrs_minecraft_gui_menu::{WidgetScreen, centred_line};
use mcrs_minecraft_gui_menu_draw::MenuLayer;

const TEXT: WidgetId = WidgetId(0);
const TEXT_ABOVE_CENTRE: i32 = 50;

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(
    ScreenEntry = ScreenEntry { replace: ScreenReplace::All },
    MenuLayer,
    Backdrop = Backdrop::PanoramaOverWorld,
    HidesHud,
    EscapeRule = EscapeRule::Refuse
)]
pub struct LevelLoadingScreen;

pub(crate) fn level_loading_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
) -> Widget {
    let text = language.get("multiplayer.downloadingTerrain").to_owned();
    centred_line(
        TEXT,
        screen.height / 2 - TEXT_ABOVE_CENTRE,
        text,
        screen,
        font,
    )
}

impl WidgetScreen for LevelLoadingScreen {
    type Source = ();

    fn build_widgets(
        &self,
        extent: GuiExtent,
        language: &ClientLanguage,
        font: &Font,
        _source: &SystemParamItem<'_, '_, Self::Source>,
    ) -> Option<impl IntoIterator<Item = Widget>> {
        Some([level_loading_screen(extent, language, font)])
    }
}
