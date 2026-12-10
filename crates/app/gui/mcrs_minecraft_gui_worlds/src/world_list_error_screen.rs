use bevy::ecs::system::SystemParamItem;
use bevy::prelude::{Component, *};
use mcrs_minecraft_client_widget::{Overflow, Widget, WidgetKind};
use mcrs_minecraft_font::{ClientLanguage, Font, Span, Wrap, wrap};
use mcrs_minecraft_gui_geometry::{BUTTON_HEIGHT, GuiExtent, GuiRect, LINE_HEIGHT};
use mcrs_minecraft_gui_layout::text_lines_extent;
use mcrs_minecraft_gui_menu::{MenuEvent, MenuEventKind, WidgetScreen};
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_screen::{Backdrop, EscapeRule, ScreenEntry, ScreenReplace};
use mcrs_minecraft_gui_session::WorldScreen;
use mcrs_minecraft_widget_kernel::{WidgetEvent, WidgetId};

const GRADIENT_TOP: u32 = 0xFF40_2020;
const GRADIENT_BOTTOM: u32 = 0xFF50_1010;

const TITLE: WidgetId = WidgetId(0);
const REASON: WidgetId = WidgetId(1);
pub(crate) const CANCEL: WidgetId = WidgetId(2);

const TITLE_Y: i32 = 90;
const REASON_Y: i32 = 110;
const REASON_MARGIN: i32 = 50;
const BUTTON_Y: i32 = 140;
const BUTTON_WIDTH: i32 = 200;

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(
    ScreenEntry = ScreenEntry { replace: ScreenReplace::All },
    EscapeRule = EscapeRule::Refuse,
    Backdrop = Backdrop::Gradient { top: GRADIENT_TOP, bottom: GRADIENT_BOTTOM },
    MenuLayer,
    WorldScreen = WorldScreen::Dialog
)]
pub(crate) struct WorldListErrorScreen;

impl WidgetScreen for WorldListErrorScreen {
    type Source = ();

    fn build_widgets(
        &self,
        extent: GuiExtent,
        language: &ClientLanguage,
        font: &Font,
        _source: &SystemParamItem<'_, '_, Self::Source>,
    ) -> Option<impl IntoIterator<Item = Widget>> {
        Some(world_list_error_screen(extent, language, font))
    }
}

pub(crate) fn world_list_error_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
) -> [Widget; 3] {
    let title = language.get("selectWorld.unable_to_load");
    let reason = [Span::new(
        language.get("selectWorld.load_folder_access"),
        WHITE,
    )];
    let width = screen.width - REASON_MARGIN;
    let mut rows = Vec::new();
    wrap(&reason, width, Wrap::Tooltip, font, &mut rows);
    let lines: Vec<String> = rows
        .iter()
        .map(|row| row.iter().map(|span| span.text.as_str()).collect())
        .collect();
    let title_width = font.str_width(title);
    let reason_height = text_lines_extent(lines.iter().map(|line| font.str_width(line))).height;
    [
        Widget::new(
            TITLE,
            GuiRect::new(
                screen.width / 2 - title_width / 2,
                TITLE_Y,
                title_width,
                LINE_HEIGHT,
            ),
            title.to_owned(),
            WidgetKind::Text {
                max_width: None,
                overflow: Overflow::Cut,
            },
        ),
        Widget::new(
            REASON,
            GuiRect::new(0, REASON_Y, screen.width, reason_height),
            lines.join("\n"),
            WidgetKind::MultiLineText {
                max_width: Some(width),
                centred: true,
            },
        ),
        Widget::new(
            CANCEL,
            GuiRect::new(
                screen.width / 2 - BUTTON_WIDTH / 2,
                BUTTON_Y,
                BUTTON_WIDTH,
                BUTTON_HEIGHT,
            ),
            language.get("gui.cancel").to_owned(),
            WidgetKind::Button,
        ),
    ]
}

pub(crate) fn follow_world_list_error(
    mut events: MessageReader<MenuEvent>,
    screens: Query<(), With<WorldListErrorScreen>>,
    mut commands: Commands,
) {
    for event in events.read() {
        if screens.contains(event.screen)
            && let MenuEventKind::Widget(WidgetEvent::Activated { widget: CANCEL, .. }) = event.kind
        {
            commands.entity(event.screen).try_despawn();
        }
    }
}
