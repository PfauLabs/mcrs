use crate::create_world_screen::{CreateWorldParent, NewWorldForm, spawn_create_world_screen};
use crate::delete_world_screen::DeleteWorldScreen;
use bevy::prelude::{Commands, Component, *};
use bevy::time::Real;
use mcrs_minecraft_client_local_world::{PlayWorld, ReadWorldList, WorldList};
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_widget::{GuiInput, Overflow, Widget, WidgetKind, WidgetValue, Widgets};
use mcrs_minecraft_edit_box::EditBox;
use mcrs_minecraft_font::{ClientLanguage, Font, Span};
use mcrs_minecraft_gui_geometry::{Alignment, GuiExtent, GuiRect};
use mcrs_minecraft_gui_layout::{
    Child, Grid, GridChild, HeaderContentFooter, LayoutCell, Padding, Stack, text_line_extent,
};
use mcrs_minecraft_gui_menu::{Menu, MenuEvent, MenuEventKind, WidgetHint, widgets_of};
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_scene::{GuiPointer, GuiSize, gui_clock};
use mcrs_minecraft_gui_screen::{EscapeRule, ScreenEntry, ScreenReplace, TopScreen, WorldShown};
use mcrs_minecraft_gui_session::{
    SINGLEPLAYER, ScreenMessage, TitleScreen, WorldScreen, spawn_message_screen, spawn_title_screen,
};
use mcrs_minecraft_save::WorldSummary;
use mcrs_minecraft_widget_kernel::{SelectionList, WidgetEvent, WidgetId};

pub(crate) const TITLE: WidgetId = WidgetId(0);
pub(crate) const SEARCH: WidgetId = WidgetId(1);
pub(crate) const LIST: WidgetId = WidgetId(2);
pub(crate) const PLAY: WidgetId = WidgetId(3);
pub(crate) const CREATE: WidgetId = WidgetId(4);
pub(crate) const DELETE: WidgetId = WidgetId(5);
pub(crate) const BACK: WidgetId = WidgetId(6);

const HEADER_HEIGHT: i32 = 49;
const FOOTER_HEIGHT: i32 = 60;
const HEADER_GAP: i32 = 4;
const SEARCH_BOX: GuiExtent = GuiExtent::new(200, 20);
const ROW_HEIGHT: i32 = 36;
const ROW_WIDTH: i32 = 270;
const COLUMN_GAP: i32 = 8;
const ROW_GAP: i32 = 4;
const WIDE: GuiExtent = GuiExtent::new(150, 20);
const NARROW: GuiExtent = GuiExtent::new(71, 20);
const HINT_COLOR: u32 = 0xFFAA_AAAA;

const ACROSS: LayoutCell = LayoutCell {
    padding: Padding {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    },
    alignment: Alignment { x: 0.5, y: 0.0 },
};

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(
    ScreenEntry = ScreenEntry { replace: ScreenReplace::All },
    EscapeRule = EscapeRule::Refuse,
    MenuLayer,
    WorldScreen = WorldScreen::List
)]
pub(crate) struct SelectWorldScreen;

pub(crate) fn open_world_list(mut commands: Commands) {
    commands.write_message(ReadWorldList);
    commands.spawn(SelectWorldScreen);
}

pub(crate) fn select_world_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
) -> Option<([Widget; 7], WidgetHint)> {
    let title = language.get("selectWorld.title");
    let search = EditBox::default();
    let column = [
        Child::new(text_line_extent(font.str_width(title), None), ACROSS),
        Child::new(SEARCH_BOX, ACROSS),
    ];
    let column = Stack::column(HEADER_GAP, &column);
    let cell = |child, row, column, column_span| GridChild {
        child: Child::new(child, ACROSS),
        row,
        column,
        row_span: 1,
        column_span,
    };
    let grid = [
        cell(WIDE, 0, 0, 2),
        cell(WIDE, 0, 2, 2),
        cell(NARROW, 1, 0, 1),
        cell(NARROW, 1, 1, 1),
        cell(NARROW, 1, 2, 1),
        cell(NARROW, 1, 3, 1),
    ];
    let grid = Grid {
        row_gap: ROW_GAP,
        column_gap: COLUMN_GAP,
        children: &grid,
    };
    let header = [Child::new(column.size(), LayoutCell::CENTER)];
    let footer = [Child::new(grid.size(), LayoutCell::CENTER)];
    let mut parts = HeaderContentFooter {
        header_height: HEADER_HEIGHT,
        footer_height: FOOTER_HEIGHT,
        header: &header,
        footer: &footer,
        ..HeaderContentFooter::default()
    }
    .rects(screen);
    let (header, footer) = (parts.next()?, parts.next()?);
    let mut header = column.rects(header.x, header.y);
    let mut footer = grid.rects(footer.x, footer.y);
    let [play, create, _edit, delete, _recreate, back] = core::array::from_fn(|_| footer.next());
    let list = GuiRect::new(
        0,
        HEADER_HEIGHT,
        screen.width,
        screen
            .height
            .saturating_sub(HEADER_HEIGHT + FOOTER_HEIGHT)
            .max(0),
    );
    let button =
        |id, rect, key| Widget::new(id, rect, language.get(key).to_owned(), WidgetKind::Button);
    let widgets = [
        Widget::new(
            TITLE,
            header.next()?,
            title.to_owned(),
            WidgetKind::Text {
                max_width: None,
                overflow: Overflow::Cut,
            },
        ),
        Widget::new(
            SEARCH,
            header.next()?,
            language.get("selectWorld.search").to_owned(),
            WidgetKind::EditBox(search),
        ),
        Widget::new(
            LIST,
            list,
            String::new(),
            WidgetKind::SelectionList(SelectionList::new(0, ROW_HEIGHT).with_row_width(ROW_WIDTH)),
        ),
        button(PLAY, play?, "selectWorld.select"),
        button(CREATE, create?, "selectWorld.create"),
        button(DELETE, delete?, "selectWorld.delete"),
        button(BACK, back?, "gui.back"),
    ];
    let hint = WidgetHint {
        widget: SEARCH,
        text: vec![Span::new(language.get("gui.selectWorld.search"), HINT_COLOR).italic()],
    };
    Some((widgets, hint))
}

pub(crate) fn shown_worlds<'a>(
    list: &'a WorldList,
    query: &str,
) -> impl Iterator<Item = (usize, &'a WorldSummary)> {
    let worlds = match list {
        WorldList::Ready(worlds) => worlds.as_slice(),
        WorldList::Reading | WorldList::Unavailable(_) => &[],
    };
    let query = query.to_lowercase();
    worlds.iter().enumerate().filter(move |(_, world)| {
        query.is_empty()
            || world.name().to_lowercase().contains(&query)
            || world.folder_id.to_lowercase().contains(&query)
    })
}

pub(crate) fn search_query(widgets: &Widgets) -> &str {
    match widgets.value(SEARCH) {
        Some(WidgetValue::Text(text)) => text,
        _ => "",
    }
}

pub(crate) fn selected_world<'a>(
    widgets: &Widgets,
    list: &'a WorldList,
) -> Option<&'a WorldSummary> {
    world_at(widgets, list, selected_row(widgets)?)
}

pub(crate) fn selected_row(widgets: &Widgets) -> Option<usize> {
    match widgets.get(LIST).map(Widget::kind) {
        Some(WidgetKind::SelectionList(rows)) => rows.selected(),
        _ => None,
    }
}

pub(crate) fn world_at<'a>(
    widgets: &Widgets,
    list: &'a WorldList,
    row: usize,
) -> Option<&'a WorldSummary> {
    shown_worlds(list, search_query(widgets))
        .nth(row)
        .map(|(_, world)| world)
}

enum SelectAction {
    Play(usize),
    PlaySelected,
    Delete,
    Create,
    Back,
}

fn action(kind: MenuEventKind) -> Option<SelectAction> {
    match kind {
        MenuEventKind::Widget(WidgetEvent::Activated { widget, .. }) => match widget {
            PLAY => Some(SelectAction::PlaySelected),
            DELETE => Some(SelectAction::Delete),
            CREATE => Some(SelectAction::Create),
            BACK => Some(SelectAction::Back),
            _ => None,
        },
        MenuEventKind::Widget(WidgetEvent::RowActivated { widget: LIST, row }) => {
            Some(SelectAction::Play(row))
        }
        MenuEventKind::CloseRequested => Some(SelectAction::Back),
        _ => None,
    }
}

pub(crate) fn follow_select_world(
    mut events: MessageReader<MenuEvent>,
    screens: Query<&Menu, With<SelectWorldScreen>>,
    worlds: Res<WorldList>,
    time: Res<Time<Real>>,
    mut form: ResMut<NewWorldForm>,
    mut plays: MessageWriter<PlayWorld>,
    mut commands: Commands,
) {
    let mut left = false;
    for event in events.read() {
        if left {
            continue;
        }
        let Ok(menu) = screens.get(event.screen) else {
            continue;
        };
        let Some(action) = action(event.kind) else {
            continue;
        };
        let row = match action {
            SelectAction::Play(row) => Some(Some(row)),
            SelectAction::PlaySelected => Some(selected_row(&menu.widgets)),
            SelectAction::Delete | SelectAction::Create | SelectAction::Back => None,
        };
        if let Some(row) = row {
            if let Some(world) = row
                .and_then(|row| world_at(&menu.widgets, &worlds, row))
                .filter(|world| !world.is_disabled())
            {
                plays.write(PlayWorld {
                    folder_id: world.folder_id.clone(),
                });
                spawn_message_screen(commands.reborrow(), ScreenMessage::ReadingWorldData);
                left = true;
            }
            continue;
        }
        match action {
            SelectAction::Play(_) | SelectAction::PlaySelected => {}
            SelectAction::Delete => {
                if let Some(world) = selected_world(&menu.widgets, &worlds) {
                    commands.spawn(DeleteWorldScreen {
                        folder_id: world.folder_id.clone(),
                    });
                }
            }
            SelectAction::Create => {
                form.set_if_neq(NewWorldForm::opened(time.elapsed()));
                spawn_create_world_screen(commands.reborrow(), CreateWorldParent::SelectWorld);
            }
            SelectAction::Back => {
                commands.entity(event.screen).try_despawn();
                spawn_title_screen(commands.reborrow(), TitleScreen::focused(SINGLEPLAYER));
                left = true;
            }
        }
    }
}

fn select_world_menu(
    extent: GuiExtent,
    input: GuiInput,
    language: &ClientLanguage,
    font: &Font,
) -> Option<Menu> {
    let (widgets, hint) = select_world_screen(extent, language, font)?;
    let mut menu = Menu::new(widgets_of(extent, input, widgets)?);
    menu.hints = vec![hint];
    Some(menu)
}

pub(crate) fn lay_out_select_world(
    mut screens: Query<
        (
            Entity,
            Option<&mut Menu>,
            Has<TopScreen>,
            Option<Ref<TopScreen>>,
        ),
        With<SelectWorldScreen>,
    >,
    (size, pointer, time): (Res<GuiSize>, Res<GuiPointer>, Res<Time<Real>>),
    (language, font): (Res<ClientLanguage>, Res<Font>),
    (options, world): (Res<ClientOptions>, Res<WorldShown>),
    mut commands: Commands,
    mut events: Local<Vec<WidgetEvent>>,
) {
    let extent = GuiExtent::new(size.width, size.height);
    for (screen, menu, is_top, top) in &mut screens {
        if !is_top {
            continue;
        }
        let returned = top.is_some_and(|top| top.is_added())
            && menu.as_ref().is_none_or(|menu| !menu.is_added());
        let input = menu.as_ref().map_or_else(
            || GuiInput::new(pointer.point()),
            |menu| menu.widgets.input(),
        );
        let Some(mut built) = select_world_menu(extent, input, &language, &font) else {
            continue;
        };
        match menu {
            Some(mut menu) if !returned => {
                if menu.widgets.screen() != extent
                    || options.is_changed()
                    || language.is_changed()
                    || world.is_changed()
                {
                    menu.rearrange(built);
                }
            }
            _ => {
                built
                    .widgets
                    .focus_initial(Some(SEARCH), gui_clock(&time), &mut events);
                events.clear();
                commands.entity(screen).try_insert(built);
            }
        }
    }
}

#[cfg(test)]
mod follow_select_world_tests {
    mod jar {
        use bevy::input::ButtonState;
        use bevy::input::keyboard::{Key, KeyboardInput};
        use bevy::window::CursorGrabMode;
        use mcrs_minecraft_client_widget::{Widget, WidgetKind};

        use mcrs_minecraft_client_local_world::{DeleteWorld, ReadWorldList};

        use mcrs_minecraft_gui_session::{ACCESSIBILITY, OPTIONS};

        use super::super::*;
        use crate::worlds_test_app::{Stacked, stacked, title_app, top, world};
        use mcrs_minecraft_gui_fixtures::gui_test_app::{
            advance, click, drained, grab_mode, press, shown_menu, tap_escape, type_text,
        };

        fn the_screens_of_the_title_screen_close_to_it_and_escape_leaves_it_open() {
            let mut app = title_app();
            let shown = |app: &App| {
                let menu = shown_menu(app.world()).unwrap();
                (stacked(app), menu.widgets.focused())
            };
            type Step = fn(&mut App);
            let steps: [Step; 7] = [
                tap_escape,
                |app| click(app, 120, 165),
                tap_escape,
                |app| click(app, 210, 140),
                |app| click(app, 200, 220),
                |app| click(app, 213, 118),
                tap_escape,
            ];
            let title = Stacked::Title;
            let mut seen = vec![shown(&app)];
            for step in steps {
                step(&mut app);
                seen.push(shown(&app));
            }
            assert_eq!(
                seen,
                [
                    (vec![title], None),
                    (vec![title], None),
                    (vec![title, Stacked::Options], None),
                    (vec![title], Some(OPTIONS)),
                    (vec![title, Stacked::AccessibilitySettings], None),
                    (vec![title], Some(ACCESSIBILITY)),
                    (vec![Stacked::SelectWorld], Some(SEARCH)),
                    (vec![title], Some(SINGLEPLAYER)),
                ]
            );
            assert_eq!(grab_mode(&mut app), CursorGrabMode::None);

            click(&mut app, 220, 165);
            assert_eq!(app.should_exit(), Some(AppExit::Success));
        }

        #[expect(
            clippy::too_many_lines,
            reason = "one flow walks the list, the search, the selection and each button"
        )]
        fn select_world_follows_the_list_the_search_and_the_selection() {
            let mut app = title_app();
            let version = mcrs_minecraft_core::VERSION.world_version;
            app.insert_resource(WorldList::Ready(vec![
                world("alpha", "Alpha", false, version),
                world("beta", "Beta", true, version),
                world("gamma", "Gamma", false, version - 1),
            ]));
            click(&mut app, 213, 118);
            assert_eq!(drained::<ReadWorldList>(&mut app), [ReadWorldList]);
            let state = |app: &App| {
                let menu = shown_menu(app.world()).unwrap();
                let Some(WidgetKind::SelectionList(list)) =
                    menu.widgets.get(LIST).map(Widget::kind)
                else {
                    panic!("no world list");
                };
                let active = |id| menu.widgets.get(id).unwrap().active;
                (
                    top(app),
                    list.rows(),
                    list.selected(),
                    active(PLAY),
                    active(DELETE),
                )
            };
            let shown =
                |rows, selected, play, delete| (Stacked::SelectWorld, rows, selected, play, delete);
            type Step = fn(&mut App);
            let steps: [(Step, _); 7] = [
                (|_| {}, shown(3, None, false, false)),
                (|app| click(app, 213, 60), shown(3, Some(0), true, true)),
                (|app| click(app, 213, 96), shown(3, Some(1), false, true)),
                (|app| click(app, 213, 132), shown(3, Some(2), false, true)),
                (
                    |app| {
                        click(app, 213, 31);
                        type_text(app, "GA");
                    },
                    shown(1, Some(0), false, true),
                ),
                (|app| type_text(app, "x"), shown(0, None, false, false)),
                (
                    |app| {
                        for _ in 0..3 {
                            press(app, KeyCode::Backspace, Key::Backspace, None);
                        }
                    },
                    shown(3, None, false, false),
                ),
            ];
            for (step, expected) in steps {
                step(&mut app);
                assert_eq!(state(&app), expected);
            }

            let alpha = || "alpha".to_owned();
            advance(&mut app, 0);
            let select_alpha = |app: &mut App| {
                advance(app, 1000);
                click(app, 213, 60);
            };
            select_alpha(&mut app);
            click(&mut app, 173, 222);
            assert_eq!(top(&app), Stacked::DeleteWorld);
            click(&mut app, 290, 145);
            assert_eq!(state(&app), shown(3, None, false, false));
            assert_eq!(drained::<ReadWorldList>(&mut app), [ReadWorldList]);
            select_alpha(&mut app);
            click(&mut app, 173, 222);
            tap_escape(&mut app);
            assert_eq!(top(&app), Stacked::SelectWorld);
            select_alpha(&mut app);
            click(&mut app, 173, 222);
            click(&mut app, 136, 145);
            assert_eq!(top(&app), Stacked::SelectWorld);
            assert_eq!(
                drained::<DeleteWorld>(&mut app),
                [DeleteWorld { folder_id: alpha() }]
            );

            click(&mut app, 292, 198);
            assert_eq!(
                top(&app),
                Stacked::CreateWorld(CreateWorldParent::SelectWorld)
            );
            tap_escape(&mut app);
            assert_eq!(top(&app), Stacked::SelectWorld);
            assert_eq!(drained::<ReadWorldList>(&mut app), [ReadWorldList]);

            tap_escape(&mut app);
            assert_eq!(stacked(&app), [Stacked::Title]);

            click(&mut app, 213, 118);
            select_alpha(&mut app);
            let play = |app: &mut App| {
                press(app, KeyCode::Enter, Key::Enter, None);
                (top(app), drained::<PlayWorld>(app))
            };
            let play_then_move_down = |app: &mut App| {
                for (key_code, logical_key) in [
                    (KeyCode::Enter, Key::Enter),
                    (KeyCode::ArrowDown, Key::ArrowDown),
                ] {
                    app.world_mut().write_message(KeyboardInput {
                        key_code,
                        logical_key,
                        state: ButtonState::Pressed,
                        text: None,
                        repeat: false,
                        window: Entity::PLACEHOLDER,
                    });
                }
                app.update();
                (top(app), drained::<PlayWorld>(app))
            };
            let reading = Stacked::Message(ScreenMessage::ReadingWorldData);
            assert_eq!(
                [play_then_move_down(&mut app), play(&mut app)],
                [
                    (reading, vec![PlayWorld { folder_id: alpha() }]),
                    (reading, Vec::new())
                ]
            );
        }

        #[test]
        fn the_world_screens_follow_the_world_list_the_search_and_the_title_screen() {
            the_screens_of_the_title_screen_close_to_it_and_escape_leaves_it_open();
            select_world_follows_the_list_the_search_and_the_selection();
            crate::create_world_screen::follow_create_world_tests::jar::create_new_world_writes_the_values_of_both_tabs();
            crate::worlds_plugin::tests::jar::singleplayer_waits_for_the_answer_to_its_read();
        }
    }
}

#[cfg(test)]
mod tests {
    mod jar {
        use mcrs_minecraft_client_widget::GuiInput;
        use mcrs_minecraft_gui_geometry::GuiPoint;
        use time::UtcOffset;

        use super::super::*;
        use crate::create_world_screen::{NewWorldForm, create_world_menu};
        use crate::delete_world_screen::delete_world_screen;
        use crate::world_entry::world_entry;
        use crate::world_list_error_screen::world_list_error_screen;
        use crate::worlds_test_app::{world, world_types};
        use mcrs_minecraft_gui_fixtures::gui_test_assets::GUI;
        use mcrs_minecraft_gui_fixtures::gui_test_assets::corpus_font;
        use mcrs_minecraft_gui_fixtures::gui_test_assets::corpus_language;
        use mcrs_minecraft_gui_menu::widgets_of;

        #[test]
        #[expect(
            clippy::too_many_lines,
            reason = "one table lists the bounds of every widget of the world screens"
        )]
        fn the_world_screens_sit_where_their_rules_place_them() {
            let language = corpus_language();
            let font = corpus_font();
            let (select, _) = select_world_screen(GUI, language, font).unwrap();
            let delete = delete_world_screen(GUI, language, font, "Alpha").unwrap();
            let mut placed: Vec<(String, GuiRect)> = select
                .iter()
                .chain(&delete)
                .map(|widget| (widget.caption.clone(), widget.rect()))
                .collect();
            let input = GuiInput::new(GuiPoint::new(0, 0));
            let mut widgets = widgets_of(GUI, input, select).unwrap();
            widgets.set_rows(LIST, 1);
            let list = widgets.get(LIST).unwrap();
            if let WidgetKind::SelectionList(rows) = list.kind() {
                placed.extend(
                    rows.row_rect(list.rect(), 0)
                        .map(|row| (String::new(), row)),
                );
            }
            let alpha = world(
                "alpha",
                "Alpha",
                false,
                mcrs_minecraft_core::VERSION.world_version,
            );
            let east = UtcOffset::from_hms(9, 0, 0).unwrap();
            for offset in [UtcOffset::UTC, east] {
                let entry = world_entry(LIST, 0, &alpha, language, font, offset);
                placed.extend(entry.lines.iter().map(|line| {
                    let text: String = line.spans.iter().map(|span| span.text.as_str()).collect();
                    (text, GuiRect::new(line.offset.x, line.offset.y, 0, 0))
                }));
            }
            placed.extend(
                world_list_error_screen(GUI, language, font)
                    .iter()
                    .map(|widget| (widget.caption.clone(), widget.rect())),
            );
            let create = create_world_menu(
                GUI,
                input,
                language,
                font,
                &world_types(),
                &NewWorldForm::default(),
            )
            .unwrap();
            for widget in create.widgets.iter() {
                let rect = widget.rect();
                match widget.kind() {
                    WidgetKind::TabBar(bar) => {
                        placed.extend(bar.tabs().iter().enumerate().map(|(index, tab)| {
                            (
                                tab.label.clone(),
                                bar.tab_frame(rect, index, 0, 0).unwrap().bounds,
                            )
                        }));
                    }
                    WidgetKind::Text { .. } => {
                        placed.push((widget.caption.clone(), GuiRect::new(rect.x, rect.y, 0, 0)));
                    }
                    _ => placed.push((widget.caption.clone(), rect)),
                }
            }
            let expected = [
                ("Select World", GuiRect::new(182, 8, 62, 9)),
                ("search for worlds", GuiRect::new(113, 21, 200, 20)),
                ("", GuiRect::new(0, 49, 427, 131)),
                ("Play Selected World", GuiRect::new(59, 188, 150, 20)),
                ("Create New World", GuiRect::new(217, 188, 150, 20)),
                ("Delete", GuiRect::new(138, 212, 71, 20)),
                ("Back", GuiRect::new(296, 212, 71, 20)),
                (
                    "Are you sure you want to delete this world?",
                    GuiRect::new(101, 85, 224, 9),
                ),
                (
                    "'Alpha' will be lost forever! (A long time!)",
                    GuiRect::new(112, 102, 202, 9),
                ),
                ("Delete", GuiRect::new(61, 135, 150, 20)),
                ("Cancel", GuiRect::new(215, 135, 150, 20)),
                ("", GuiRect::new(78, 51, 270, 36)),
                ("Alpha", GuiRect::new(35, 1, 0, 0)),
                ("alpha (11/14/26, 3:07 PM)", GuiRect::new(35, 12, 0, 0)),
                ("Survival Mode, Version: 1.0", GuiRect::new(35, 21, 0, 0)),
                ("Alpha", GuiRect::new(35, 1, 0, 0)),
                ("alpha (11/15/26, 12:07 AM)", GuiRect::new(35, 12, 0, 0)),
                ("Survival Mode, Version: 1.0", GuiRect::new(35, 21, 0, 0)),
                ("Unable to load worlds", GuiRect::new(159, 90, 109, 9)),
                (
                    "Unable to read or access the folder where game worlds are saved!",
                    GuiRect::new(0, 110, 427, 9),
                ),
                ("Cancel", GuiRect::new(113, 140, 200, 20)),
                ("Game", GuiRect::new(28, 0, 186, 24)),
                ("World", GuiRect::new(214, 0, 186, 24)),
                ("World Name", GuiRect::new(109, 30, 0, 0)),
                ("", GuiRect::new(109, 43, 208, 20)),
                ("Game Mode: Survival", GuiRect::new(108, 71, 210, 20)),
                ("World Type: Default", GuiRect::new(58, 35, 150, 20)),
                ("Seed for the world generator", GuiRect::new(58, 63, 0, 0)),
                ("", GuiRect::new(58, 76, 308, 20)),
                ("Create New World", GuiRect::new(59, 214, 150, 20)),
                ("Cancel", GuiRect::new(217, 214, 150, 20)),
            ]
            .map(|(caption, rect)| (caption.to_owned(), rect));
            assert_eq!(placed, expected);
        }
    }
}
