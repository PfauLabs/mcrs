use bevy::ecs::system::SystemParamItem;
use bevy::prelude::{Component, Res, *};
use mcrs_minecraft_client_local_world::{DeleteWorld, ReadWorldList, WorldList};
use mcrs_minecraft_client_widget::{Overflow, Widget, WidgetKind};
use mcrs_minecraft_font::{ClientLanguage, Font, Span, Wrap, wrap};
use mcrs_minecraft_gui_geometry::{Alignment, BUTTON_HEIGHT, BUTTON_WIDTH, GuiExtent, GuiRect};
use mcrs_minecraft_gui_layout::{
    Child, LayoutCell, Padding, Stack, text_line_extent, text_lines_extent,
};
use mcrs_minecraft_gui_menu::{MenuEvent, MenuEventKind, WidgetScreen};
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_screen::{EscapeRule, ScreenEntry};
use mcrs_minecraft_gui_session::WorldScreen;
use mcrs_minecraft_widget_kernel::{WidgetEvent, WidgetId};

const TITLE: WidgetId = WidgetId(0);
const MESSAGE: WidgetId = WidgetId(1);
pub(crate) const DELETE: WidgetId = WidgetId(2);
pub(crate) const CANCEL: WidgetId = WidgetId(3);

const COLUMN_GAP: i32 = 8;
const BUTTON_GAP: i32 = 4;
const BUTTON_PADDING_TOP: i32 = 16;
const MESSAGE_MARGIN: i32 = 50;
const MESSAGE_ROWS: usize = 15;

#[derive(Component, Debug, Clone, PartialEq, Eq)]
#[require(
    ScreenEntry,
    EscapeRule = EscapeRule::Refuse,
    MenuLayer,
    WorldScreen = WorldScreen::Dialog
)]
pub(crate) struct DeleteWorldScreen {
    pub(crate) folder_id: String,
}

impl WidgetScreen for DeleteWorldScreen {
    type Source = Res<'static, WorldList>;

    fn build_widgets(
        &self,
        extent: GuiExtent,
        language: &ClientLanguage,
        font: &Font,
        source: &SystemParamItem<'_, '_, Self::Source>,
    ) -> Option<impl IntoIterator<Item = Widget>> {
        let worlds = match &**source {
            WorldList::Ready(worlds) => worlds.as_slice(),
            WorldList::Reading | WorldList::Unavailable(_) => &[],
        };
        let name = worlds
            .iter()
            .find(|world| world.folder_id == self.folder_id)
            .map_or(self.folder_id.as_str(), |world| world.name());
        delete_world_screen(extent, language, font, name)
    }
}

pub(crate) fn delete_world_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    name: &str,
) -> Option<[Widget; 4]> {
    let title = language.get("selectWorld.deleteQuestion");
    let warning = language.translate(
        "selectWorld.deleteWarning",
        WHITE,
        &[vec![Span::new(name, WHITE)]],
    );
    let width = screen.width - MESSAGE_MARGIN;
    let mut rows = Vec::new();
    wrap(&warning, width, Wrap::Tooltip, font, &mut rows);
    rows.truncate(MESSAGE_ROWS);
    let lines: Vec<String> = rows
        .iter()
        .map(|row| row.iter().map(|span| span.text.as_str()).collect())
        .collect();
    let across = |top| LayoutCell {
        padding: Padding {
            top,
            ..Padding::default()
        },
        alignment: Alignment { x: 0.5, y: 0.0 },
    };
    let button = Child::new(
        GuiExtent::new(BUTTON_WIDTH, BUTTON_HEIGHT),
        across(BUTTON_PADDING_TOP),
    );
    let buttons = [button, button];
    let buttons = Stack::row(BUTTON_GAP, &buttons);
    let children = [
        Child::new(text_line_extent(font.str_width(title), None), across(0)),
        Child::new(
            text_lines_extent(lines.iter().map(|line| font.str_width(line))),
            across(0),
        ),
        Child::new(buttons.size(), across(0)),
    ];
    let column = Stack::column(COLUMN_GAP, &children);
    let at =
        GuiRect::new(0, 0, screen.width, screen.height).align(column.size(), Alignment::CENTER);
    let mut rects = column.rects(at.x, at.y);
    let (title_rect, message_rect, row) = (rects.next()?, rects.next()?, rects.next()?);
    let mut buttons = buttons.rects(row.x, row.y);
    Some([
        Widget::new(
            TITLE,
            title_rect,
            title.to_owned(),
            WidgetKind::Text {
                max_width: None,
                overflow: Overflow::Cut,
            },
        ),
        Widget::new(
            MESSAGE,
            message_rect,
            lines.join("\n"),
            WidgetKind::MultiLineText {
                max_width: Some(width),
                centred: true,
            },
        ),
        Widget::new(
            DELETE,
            buttons.next()?,
            language.get("selectWorld.deleteButton").to_owned(),
            WidgetKind::Button,
        ),
        Widget::new(
            CANCEL,
            buttons.next()?,
            language.get("gui.cancel").to_owned(),
            WidgetKind::Button,
        ),
    ])
}

pub(crate) fn follow_delete_world(
    mut events: MessageReader<MenuEvent>,
    screens: Query<&DeleteWorldScreen>,
    mut deletes: MessageWriter<DeleteWorld>,
    mut reads: MessageWriter<ReadWorldList>,
    mut commands: Commands,
) {
    for event in events.read() {
        let Ok(screen) = screens.get(event.screen) else {
            continue;
        };
        match event.kind {
            MenuEventKind::Widget(WidgetEvent::Activated { widget: DELETE, .. }) => {
                deletes.write(DeleteWorld {
                    folder_id: screen.folder_id.clone(),
                });
            }
            MenuEventKind::Widget(WidgetEvent::Activated { widget: CANCEL, .. })
            | MenuEventKind::CloseRequested => {
                reads.write(ReadWorldList);
            }
            _ => continue,
        }
        commands.entity(event.screen).try_despawn();
    }
}
