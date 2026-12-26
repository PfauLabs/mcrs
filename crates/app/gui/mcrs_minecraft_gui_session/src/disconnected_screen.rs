use bevy::ecs::system::SystemParamItem;
use bevy::prelude::{Component, Res, Resource};
use mcrs_minecraft_client_connection::ConnectionEnd;
use mcrs_minecraft_client_local_world::{LocalServerError, WorldStoreError};
use mcrs_minecraft_client_widget::{Overflow, Widget, WidgetKind};
use mcrs_minecraft_gui_geometry::{Alignment, BUTTON_HEIGHT, GuiExtent, GuiRect};
use mcrs_minecraft_gui_layout::{
    Child, LayoutCell, Padding, Stack, text_line_extent, text_lines_extent,
};
use mcrs_minecraft_gui_menu::WidgetScreen;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_widget_kernel::WidgetId;

use mcrs_minecraft_font::{ClientLanguage, Wrap, wrap};
use mcrs_minecraft_font::{Font, Span};
use mcrs_minecraft_gui_screen::EscapeRule;
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::ScreenReplace;

use mcrs_minecraft_gui_menu_draw::MenuLayer;

pub(crate) const TITLE: WidgetId = WidgetId(0);
pub(crate) const REASON: WidgetId = WidgetId(1);
pub(crate) const BACK: WidgetId = WidgetId(2);

const TEXT_PADDING: i32 = 10;
const BUTTON_PADDING: i32 = 2;
const REASON_MARGIN: i32 = 50;
const BUTTON_WIDTH: i32 = 200;

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(
    ScreenEntry = ScreenEntry { replace: ScreenReplace::All },
    MenuLayer,
    EscapeRule = EscapeRule::Refuse
)]
pub struct DisconnectedScreen;

#[derive(Resource, Default)]
pub struct DisconnectReason(pub Option<Reason>);

#[derive(Clone, Debug)]
pub enum Reason {
    Aborted,
    Connection(ConnectionEnd),
    LocalServer(LocalServerError),
    WorldStore(WorldStoreError),
}

impl Reason {
    pub(crate) fn title_key(&self) -> &'static str {
        match self {
            Self::Connection(ConnectionEnd::JoinFailed(_)) => "connect.failed",
            Self::Aborted | Self::Connection(_) => "disconnect.lost",
            Self::LocalServer(_) | Self::WorldStore(_) => "selectWorld.access_failure",
        }
    }

    pub(crate) fn text(&self, language: &ClientLanguage) -> String {
        match self {
            Self::Aborted => language.get("connect.aborted").to_owned(),
            Self::Connection(ConnectionEnd::Kicked(text)) => language.plain_text(text),
            Self::Connection(ConnectionEnd::JoinFailed(cause)) => language.plain_text(cause),
            Self::Connection(ConnectionEnd::Lost(cause)) => cause.clone(),
            Self::Connection(ConnectionEnd::PacketError { .. }) => {
                language.get("disconnect.packetError").to_owned()
            }
            Self::Connection(end) => end.to_string(),
            Self::LocalServer(LocalServerError::Held) | Self::WorldStore(WorldStoreError::Held) => {
                language.get("selectWorld.locked").to_owned()
            }
            Self::LocalServer(error) => error.to_string(),
            Self::WorldStore(error) => error.to_string(),
        }
    }
}

impl WidgetScreen for DisconnectedScreen {
    type Source = Res<'static, DisconnectReason>;

    fn build_widgets(
        &self,
        extent: GuiExtent,
        language: &ClientLanguage,
        font: &Font,
        source: &SystemParamItem<'_, '_, Self::Source>,
    ) -> Option<impl IntoIterator<Item = Widget>> {
        let title_key = source
            .0
            .as_ref()
            .map_or("disconnect.lost", Reason::title_key);
        let spans: Vec<Span> = source
            .0
            .iter()
            .map(|reason| Span::new(reason.text(language), WHITE))
            .collect();
        disconnected_screen(extent, language, font, title_key, &spans)
    }
}

pub(crate) fn centred_cell(padding: i32) -> LayoutCell {
    LayoutCell {
        padding: Padding {
            left: padding,
            top: padding,
            right: padding,
            bottom: padding,
        },
        alignment: Alignment { x: 0.5, y: 0.0 },
    }
}

pub(crate) fn disconnected_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    title_key: &str,
    reason: &[Span],
) -> Option<[Widget; 3]> {
    let title = language.get(title_key);
    let mut rows = Vec::new();
    wrap(
        reason,
        screen.width - REASON_MARGIN,
        Wrap::Tooltip,
        font,
        &mut rows,
    );
    let lines: Vec<String> = rows
        .iter()
        .map(|row| row.iter().map(|span| span.text.as_str()).collect())
        .collect();
    let children = [
        Child::new(
            text_line_extent(font.str_width(title), None),
            centred_cell(TEXT_PADDING),
        ),
        Child::new(
            text_lines_extent(lines.iter().map(|line| font.str_width(line))),
            centred_cell(TEXT_PADDING),
        ),
        Child::new(
            GuiExtent::new(BUTTON_WIDTH, BUTTON_HEIGHT),
            centred_cell(BUTTON_PADDING),
        ),
    ];
    let column = Stack::column(0, &children);
    let at =
        GuiRect::new(0, 0, screen.width, screen.height).align(column.size(), Alignment::CENTER);
    let mut rects = column.rects(at.x, at.y);
    Some([
        Widget::new(
            TITLE,
            rects.next()?,
            title.to_owned(),
            WidgetKind::Text {
                max_width: None,
                overflow: Overflow::Cut,
            },
        ),
        Widget::new(
            REASON,
            rects.next()?,
            lines.join("\n"),
            WidgetKind::MultiLineText {
                max_width: Some(screen.width - REASON_MARGIN),
                centred: true,
            },
        ),
        Widget::new(
            BACK,
            rects.next()?,
            language.get("gui.toTitle").to_owned(),
            WidgetKind::Button,
        ),
    ])
}
