use bevy::ecs::system::SystemParamItem;
use bevy::prelude::Component;
use mcrs_minecraft_client_widget::{Overflow, Widget, WidgetKind};
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_geometry::{Alignment, BUTTON_HEIGHT, GuiExtent, GuiRect};
use mcrs_minecraft_gui_layout::{Child, Stack, text_line_extent};
use mcrs_minecraft_gui_menu::{Rearrange, WidgetScreen};
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_screen::{Backdrop, EscapeRule, HidesHud, ScreenEntry, ScreenReplace};
use mcrs_minecraft_widget_kernel::WidgetId;

use crate::disconnected_screen::centred_cell;

const TEXT: WidgetId = WidgetId(0);
pub(crate) const DISCONNECT: WidgetId = WidgetId(1);

const INACTIVE_TICKS: u32 = 600;
const PADDING: i32 = 10;
const BUTTON_WIDTH: i32 = 150;

#[derive(Component, Clone, Copy, Debug, Default)]
#[require(
    ScreenEntry = ScreenEntry { replace: ScreenReplace::All },
    MenuLayer,
    Backdrop = Backdrop::PanoramaOverWorld,
    HidesHud,
    EscapeRule = EscapeRule::Refuse
)]
pub(crate) struct ReconfiguringScreen {
    ticks: u32,
}

impl ReconfiguringScreen {
    pub(crate) fn tick(&mut self) -> bool {
        self.ticks = self.ticks.saturating_add(1);
        self.ticks == INACTIVE_TICKS
    }
}

impl WidgetScreen for ReconfiguringScreen {
    type Source = ();

    const REARRANGE: Rearrange = Rearrange::KeepWidgets;

    fn build_widgets(
        &self,
        extent: GuiExtent,
        language: &ClientLanguage,
        font: &Font,
        _source: &SystemParamItem<'_, '_, Self::Source>,
    ) -> Option<impl IntoIterator<Item = Widget>> {
        let text = language.get("connect.reconfiguring");
        let cell = centred_cell(PADDING);
        let children = [
            Child::new(text_line_extent(font.str_width(text), None), cell),
            Child::new(GuiExtent::new(BUTTON_WIDTH, BUTTON_HEIGHT), cell),
        ];
        let column = Stack::column(0, &children);
        let at =
            GuiRect::new(0, 0, extent.width, extent.height).align(column.size(), Alignment::CENTER);
        let mut rects = column.rects(at.x, at.y);
        let line = WidgetKind::Text {
            max_width: None,
            overflow: Overflow::Cut,
        };
        let text = Widget::new(TEXT, rects.next()?, text.to_owned(), line);
        let mut button = Widget::new(
            DISCONNECT,
            rects.next()?,
            language.get("menu.disconnect").to_owned(),
            WidgetKind::Button,
        );
        button.active = self.ticks >= INACTIVE_TICKS;
        Some([text, button])
    }
}
