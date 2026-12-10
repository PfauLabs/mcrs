use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_local_world::{PlayWorld, WorldList};
use mcrs_minecraft_client_widget::WidgetEvent;
use mcrs_minecraft_gui_menu::{Menu, MenuEvent, MenuEventKind};

use crate::create_world_screen::{CreateWorldParent, NewWorldForm, spawn_create_world_screen};
use crate::delete_world_screen::DeleteWorldScreen;
use crate::message_screen::{ScreenMessage, spawn_message_screen};
use crate::select_world_screen::{self, SelectWorldScreen, selected_world, world_at};
use crate::show_title_screen::spawn_title_screen;
use crate::title_screen::{self, TitleScreen};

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
            select_world_screen::PLAY => Some(SelectAction::PlaySelected),
            select_world_screen::DELETE => Some(SelectAction::Delete),
            select_world_screen::CREATE => Some(SelectAction::Create),
            select_world_screen::BACK => Some(SelectAction::Back),
            _ => None,
        },
        MenuEventKind::Widget(WidgetEvent::RowActivated {
            widget: select_world_screen::LIST,
            row,
        }) => Some(SelectAction::Play(row)),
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
            SelectAction::PlaySelected => Some(select_world_screen::selected_row(&menu.widgets)),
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
                spawn_title_screen(
                    commands.reborrow(),
                    TitleScreen::focused(title_screen::SINGLEPLAYER),
                );
                left = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    mod jar {
        use bevy::input::ButtonState;
        use bevy::input::keyboard::{Key, KeyboardInput};
        use bevy::window::CursorGrabMode;
        use mcrs_minecraft_client_widget::{Widget, WidgetKind};

        use mcrs_minecraft_client_local_world::{DeleteWorld, ReadWorldList};

        use super::super::*;
        use crate::menu_test_app::{
            Stacked, advance, click, drained, grab_mode, press, shown_menu, stacked, tap_escape,
            title_app, top, type_text, world,
        };

        #[test]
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
                    (vec![title], Some(title_screen::OPTIONS)),
                    (vec![title, Stacked::AccessibilitySettings], None),
                    (vec![title], Some(title_screen::ACCESSIBILITY)),
                    (
                        vec![Stacked::SelectWorld],
                        Some(select_world_screen::SEARCH)
                    ),
                    (vec![title], Some(title_screen::SINGLEPLAYER)),
                ]
            );
            assert_eq!(grab_mode(&mut app), CursorGrabMode::None);

            click(&mut app, 220, 165);
            assert_eq!(app.should_exit(), Some(AppExit::Success));
        }

        #[test]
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
                let Some(WidgetKind::SelectionList(list)) = menu
                    .widgets
                    .get(select_world_screen::LIST)
                    .map(Widget::kind)
                else {
                    panic!("no world list");
                };
                let active = |id| menu.widgets.get(id).unwrap().active;
                (
                    top(app),
                    list.rows(),
                    list.selected(),
                    active(select_world_screen::PLAY),
                    active(select_world_screen::DELETE),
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
    }
}
