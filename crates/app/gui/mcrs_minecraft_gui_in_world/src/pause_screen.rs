use bevy::ecs::system::SystemParamItem;
use bevy::prelude::*;
use mcrs_minecraft_client_local_world::LocalServer;
use mcrs_minecraft_client_widget::{Widget, WidgetKind};
use mcrs_minecraft_gui_geometry::{Alignment, BUTTON_HEIGHT, GuiExtent, GuiRect};
use mcrs_minecraft_gui_layout::{Child, Grid, LayoutCell, Padding, RowFill};
use mcrs_minecraft_widget_kernel::WidgetId;

use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_font::Font;
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::WorldPause;

use mcrs_minecraft_gui_menu::{WidgetScreen, centred_line};
use mcrs_minecraft_gui_menu_draw::MenuLayer;

pub(crate) const TITLE: WidgetId = WidgetId(0);
pub(crate) const BACK_TO_GAME: WidgetId = WidgetId(1);
pub(crate) const OPTIONS: WidgetId = WidgetId(2);
pub(crate) const LAST: WidgetId = WidgetId(3);

const TITLE_TOP: i32 = 40;
const FIRST_ROW_PADDING_TOP: i32 = 50;
const FULL_WIDTH: i32 = 204;
const HALF_WIDTH: i32 = 98;

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(ScreenEntry, MenuLayer, WorldPause = WorldPause::Pause)]
pub struct PauseScreen;

pub(crate) fn pause_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    last_key: &str,
) -> Option<[Widget; 4]> {
    let cell = LayoutCell {
        padding: Padding {
            left: 4,
            top: 4,
            right: 4,
            bottom: 0,
        },
        alignment: Alignment::default(),
    };
    let first = LayoutCell {
        padding: Padding {
            top: FIRST_ROW_PADDING_TOP,
            ..cell.padding
        },
        ..cell
    };
    let full = GuiExtent::new(FULL_WIDTH, BUTTON_HEIGHT);
    let half = GuiExtent::new(HALF_WIDTH, BUTTON_HEIGHT);
    let mut rows = RowFill::new(2);
    let children = [
        rows.add(Child::new(full, first), 2),
        rows.add(Child::new(half, cell), 1),
        rows.add(Child::new(full, cell), 2),
    ];
    let grid = Grid {
        children: &children,
        ..Grid::default()
    };
    let at = GuiRect::new(0, 0, screen.width, screen.height)
        .align(grid.size(), Alignment { x: 0.5, y: 0.25 });
    let mut rects = grid.rects(at.x, at.y);
    let button =
        |id, rect, key| Widget::new(id, rect, language.get(key).to_owned(), WidgetKind::Button);
    Some([
        centred_line(
            TITLE,
            TITLE_TOP,
            language.get("menu.game").to_owned(),
            screen,
            font,
        ),
        button(BACK_TO_GAME, rects.next()?, "menu.returnToGame"),
        button(OPTIONS, rects.next()?, "menu.options"),
        button(LAST, rects.next()?, last_key),
    ])
}

fn last_button_key(local_server: Option<&LocalServer>) -> &'static str {
    if local_server.is_some() {
        "menu.returnToMenu"
    } else {
        "menu.disconnect"
    }
}

impl WidgetScreen for PauseScreen {
    type Source = Option<Res<'static, LocalServer>>;

    fn build_widgets(
        &self,
        extent: GuiExtent,
        language: &ClientLanguage,
        font: &Font,
        source: &SystemParamItem<'_, '_, Self::Source>,
    ) -> Option<impl IntoIterator<Item = Widget>> {
        let last_key = last_button_key(source.as_deref());
        pause_screen(extent, language, font, last_key)
    }
}
