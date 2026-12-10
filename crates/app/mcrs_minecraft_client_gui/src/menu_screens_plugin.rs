use bevy::input::InputSystems;
use bevy::prelude::*;
use mcrs_minecraft_client_local_world::{
    CreateWorld, DeleteWorld, LocalServerStopped, OpenLocalWorld, PlayWorld, ReadWorldList,
    WorldList, WorldStoreFailed, WorldTypes,
};
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_network::client::{ConnectionEnded, LeaveRequest};
use time::UtcOffset;

use crate::create_world_screen::{CreateWorldScreen, NewWorldForm};
use crate::delete_world_screen::DeleteWorldScreen;
use crate::follow_create_world::follow_create_world;
use crate::follow_delete_world::follow_delete_world;
use crate::follow_list_answer::follow_list_answer;
use crate::follow_select_world::follow_select_world;
use crate::follow_world_list_error::follow_world_list_error;
use crate::lay_out_create_world::lay_out_create_world;
use crate::lay_out_select_world::lay_out_select_world;
use crate::message_screen::{MessageLayer, MessageScreen};
use crate::pause_plugin::PausePlugin;
use crate::select_world_screen::{SelectWorldScreen, open_world_list};
use crate::session_screens::{DisconnectReason, follow_session, show_failed_start};
use crate::session_screens_plugin::SessionScreensPlugin;
use crate::show_title_screen::show_title_screen;
use crate::title_draw::TitleLayer;
use crate::title_plugin::TitlePlugin;
use crate::title_screen::{SingleplayerEntry, TitleScreen};
use crate::world_entry::LocalOffset;
use crate::world_list_error_screen::WorldListErrorScreen;
use crate::world_rows::{PreselectedWorld, project_world_rows};
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::MenuEvent;
use mcrs_minecraft_gui_menu::MenuInputSystems;
use mcrs_minecraft_gui_menu::lay_out_widget_screen;
use mcrs_minecraft_gui_menu::{lays_out, spawned_without_menu};
use mcrs_minecraft_gui_menu_draw::MenuDrawSystems;
use mcrs_minecraft_gui_options::OptionsPlugin;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiPointerSystems;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::layer_stale;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_gui_screen::WorldShown;
use mcrs_minecraft_gui_screen::despawn_without_entry;

pub struct MenuScreensPlugin {
    pub preselected_world: Option<String>,
    pub utc_offset: UtcOffset,
    pub singleplayer: bool,
}

impl Plugin for MenuScreensPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PreselectedWorld(self.preselected_world.clone()))
            .insert_resource(LocalOffset(self.utc_offset))
            .init_resource::<WorldList>()
            .init_resource::<WorldTypes>()
            .init_resource::<NewWorldForm>()
            .init_resource::<mcrs_minecraft_gui_screen::GuiFade>()
            .init_resource::<DisconnectReason>()
            .add_message::<OpenLocalWorld>()
            .add_message::<LocalServerStopped>()
            .add_message::<ConnectionEnded>()
            .add_message::<LeaveRequest>()
            .add_message::<ReadWorldList>()
            .add_message::<PlayWorld>()
            .add_message::<DeleteWorld>()
            .add_message::<CreateWorld>()
            .add_message::<WorldStoreFailed>()
            .add_plugins((
                OptionsPlugin,
                PausePlugin,
                TitlePlugin,
                SessionScreensPlugin,
            ))
            .add_observer(despawn_without_entry::<SelectWorldScreen>)
            .add_observer(despawn_without_entry::<CreateWorldScreen>)
            .add_observer(despawn_without_entry::<DeleteWorldScreen>)
            .add_observer(despawn_without_entry::<WorldListErrorScreen>)
            .add_observer(despawn_without_entry::<MessageScreen>);
        if self.singleplayer {
            app.insert_resource(SingleplayerEntry(open_world_list));
        }
        add_world_screens(app);
        add_screen_draws(app);
    }
}

fn lays_out_world_form<K: Component>() -> impl SystemCondition<()> {
    resource_exists::<GuiAtlasLayout>
        .and_then(resource_exists::<ClientLanguage>)
        .and_then(
            any_match_filter::<(With<K>, Or<(Without<Menu>, Added<TopScreen>)>)>
                .or_else(resource_changed::<GuiSize>)
                .or_else(resource_changed::<ClientLanguage>)
                .or_else(resource_changed::<ClientOptions>)
                .or_else(resource_changed::<WorldShown>)
                .or_else(resource_changed::<NewWorldForm>)
                .or_else(resource_changed::<WorldTypes>),
        )
}

fn add_world_screens(app: &mut App) {
    app.add_systems(
        PreUpdate,
        (
            follow_session
                .run_if(
                    (|stack: Res<ScreenStack>| !stack.is_empty())
                        .or_else(on_message::<ConnectionEnded>)
                        .or_else(on_message::<LocalServerStopped>),
                )
                .after(InputSystems)
                .before(MenuInputSystems),
            follow_list_answer
                .run_if(any_match_filter::<(With<SelectWorldScreen>, With<TopScreen>)>)
                .after(follow_session)
                .before(MenuInputSystems),
            (
                lay_out_select_world.run_if(lays_out_world_form::<SelectWorldScreen>()),
                lay_out_create_world.run_if(lays_out_world_form::<CreateWorldScreen>()),
                lay_out_widget_screen::<DeleteWorldScreen>.run_if(lays_out::<DeleteWorldScreen>()),
                lay_out_widget_screen::<WorldListErrorScreen>
                    .run_if(lays_out::<WorldListErrorScreen>()),
                lay_out_widget_screen::<MessageScreen>.run_if(lays_out::<MessageScreen>()),
            )
                .after(GuiPointerSystems)
                .after(follow_session)
                .after(follow_list_answer)
                .before(MenuInputSystems),
            (
                project_world_rows.run_if(
                    any_match_filter::<(With<SelectWorldScreen>, With<TopScreen>, With<Menu>)>
                        .and_then(resource_exists::<GuiAtlasLayout>)
                        .and_then(resource_exists::<ClientLanguage>),
                ),
                show_failed_start.run_if(
                    on_message::<WorldStoreFailed>
                        .and_then(any_match_filter::<(With<Menu>, With<TopScreen>)>),
                ),
                follow_create_world.run_if(
                    any_match_filter::<(With<CreateWorldScreen>, With<TopScreen>, With<Menu>)>,
                ),
                (
                    follow_select_world,
                    follow_delete_world,
                    follow_world_list_error,
                )
                    .run_if(on_message::<MenuEvent>),
            )
                .chain()
                .after(MenuInputSystems)
                .before(show_title_screen),
        ),
    )
    .add_systems(
        PostUpdate,
        (
            lay_out_select_world.run_if(spawned_without_menu::<SelectWorldScreen>()),
            lay_out_create_world.run_if(spawned_without_menu::<CreateWorldScreen>()),
            lay_out_widget_screen::<DeleteWorldScreen>
                .run_if(spawned_without_menu::<DeleteWorldScreen>()),
            lay_out_widget_screen::<WorldListErrorScreen>
                .run_if(spawned_without_menu::<WorldListErrorScreen>()),
            lay_out_widget_screen::<MessageScreen>.run_if(spawned_without_menu::<MessageScreen>()),
        )
            .before(GuiPhase::Draw),
    );
}

fn add_screen_draws(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            (
                crate::message_screen::draw.run_if(
                    layer_stale::<MessageLayer>()
                        .or_else(resource_changed::<ScreenStack>)
                        .or_else(resource_exists_and_changed::<WorldTypes>)
                        .or_else(resource_exists_and_changed::<ClientLanguage>),
                ),
                crate::title_draw::draw.run_if(layer_stale::<TitleLayer>()),
            )
                .chain()
                .after(MenuDrawSystems)
                .in_set(GuiPhase::Draw),
            crate::title_draw::project_title_fade
                .in_set(GuiPhase::Draw)
                .run_if(
                    any_match_filter::<(With<TitleScreen>, With<TopScreen>, With<Menu>)>
                        .or_else(resource_changed::<ScreenStack>),
                ),
        ),
    );
}

#[cfg(test)]
mod tests {
    mod jar {

        use bevy::input::keyboard::{Key, KeyboardInput};
        use bevy::input::mouse::MouseButtonInput;
        use bevy::input::{ButtonState, InputPlugin};
        use bevy::time::Real;
        use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
        use mcrs_minecraft_client_local_world::{LocalServer, LocalServerPhase, LocalWorldOrigin};
        use mcrs_minecraft_gui_geometry::GuiRect;
        use mcrs_minecraft_resource_set::resource_set::ResourceSet;
        use time::UtcOffset;

        use mcrs_minecraft_client_session::Player;

        use super::super::*;
        use crate::menu_test_app::{
            Stacked, caption, click, game_app, grab_mode, insert_gui_assets, shown_menu, stacked,
            tap_escape,
        };
        use crate::message_screen::ScreenMessage;
        use crate::pause_screen::pause_screen;
        use mcrs_minecraft_game_mode::GameMode;
        use mcrs_minecraft_gui_hud::GameModeSwitcher;
        use mcrs_minecraft_gui_menu::MenuPlugin;
        use mcrs_minecraft_gui_menu_draw::MenuDrawPlugin;
        use mcrs_minecraft_gui_primitives::gui_test_assets::GUI;
        use mcrs_minecraft_gui_primitives::gui_test_assets::corpus_font;
        use mcrs_minecraft_gui_primitives::gui_test_assets::corpus_language;
        use mcrs_minecraft_gui_scene::GuiConfig;
        use mcrs_minecraft_gui_scene::GuiPointer;
        use mcrs_minecraft_gui_scene::GuiSize;
        use mcrs_minecraft_gui_screen::GuiScreenPlugin;

        #[test]
        fn escape_opens_the_pause_screen_and_back_to_game_takes_the_mouse_again() {
            let mut app = game_app();
            tap_escape(&mut app);
            assert_eq!(stacked(&app), [Stacked::Pause]);
            assert_eq!(grab_mode(&mut app), CursorGrabMode::None);
            assert!(shown_menu(app.world()).is_some());

            click(&mut app, 150, 90);
            assert!(stacked(&app).is_empty());
            assert_eq!(grab_mode(&mut app), CursorGrabMode::Locked);
            assert!(shown_menu(app.world()).is_none());
        }

        #[test]
        fn the_screen_stack_is_empty_in_the_frame_the_pause_screen_closes() {
            type Press = fn(&mut App);
            let escape: Press = |app| hold_key(app, KeyCode::Escape, Key::Escape);
            let back_to_game: Press = |app| {
                app.world_mut()
                    .resource_mut::<GuiPointer>()
                    .set_if_neq(GuiPointer::new(IVec2::new(150, 90).as_dvec2()));
                app.world_mut().write_message(MouseButtonInput {
                    button: MouseButton::Left,
                    state: ButtonState::Pressed,
                    window: Entity::PLACEHOLDER,
                });
            };
            for (case, press) in [("escape", escape), ("back to game", back_to_game)] {
                let mut app = game_app();
                tap_escape(&mut app);
                assert!(
                    !app.world().resource::<ScreenStack>().is_empty(),
                    "{case}: the pause screen is on the stack"
                );
                press(&mut app);
                app.update();
                assert_eq!(grab_mode(&mut app), CursorGrabMode::Locked, "{case}");
                assert!(
                    app.world().resource::<ScreenStack>().is_empty(),
                    "{case}: the stack after one frame"
                );
            }
        }

        #[test]
        fn escape_closes_an_open_switcher_without_opening_the_pause_screen() {
            let mut app = game_app();
            app.world_mut().spawn(GameModeSwitcher(GameMode::Creative));
            app.update();
            app.world_mut()
                .query_filtered::<&mut CursorOptions, With<PrimaryWindow>>()
                .single_mut(app.world_mut())
                .unwrap()
                .grab_mode = CursorGrabMode::Locked;
            tap_escape(&mut app);
            assert_eq!(grab_mode(&mut app), CursorGrabMode::Locked);
            assert!(app.world().resource::<ScreenStack>().is_empty());
        }

        #[test]
        fn escape_before_the_atlas_loads_shows_the_pause_screen_once_it_loads() {
            let mut app = App::new();
            app.add_plugins((
                InputPlugin,
                GuiScreenPlugin,
                MenuPlugin,
                MenuDrawPlugin,
                MenuScreensPlugin {
                    preselected_world: None,
                    utc_offset: UtcOffset::UTC,
                    singleplayer: true,
                },
            ))
            .insert_resource(GuiConfig {
                scale: 1,
                cursor: None,
                frozen_ticks: None,
                advanced_tooltips: false,
            })
            .insert_resource(GuiSize {
                width: GUI.width,
                height: GUI.height,
                scale: 1,
                framebuffer: UVec2::new(GUI.width.unsigned_abs(), GUI.height.unsigned_abs()),
            })
            .insert_resource(GuiPointer::default())
            .init_resource::<ClientOptions>()
            .init_resource::<Time<Real>>();
            app.world_mut().spawn((Window::default(), PrimaryWindow));
            app.world_mut().spawn(Player);
            app.insert_resource(WorldShown::Shown);
            app.update();
            let language = ClientLanguage::load(ResourceSet::corpus().files()).unwrap();
            tap_escape(&mut app);
            assert_eq!(stacked(&app), [Stacked::Pause]);
            assert!(shown_menu(app.world()).is_none());

            insert_gui_assets(app.world_mut());
            app.insert_resource(language);
            app.update();
            assert!(shown_menu(app.world()).is_some());
        }

        #[test]
        fn options_then_done_walks_from_the_pause_screen_and_back() {
            let mut app = game_app();
            tap_escape(&mut app);
            click(&mut app, 150, 110);
            let pause = Stacked::Pause;
            assert_eq!(stacked(&app), [pause, Stacked::Options]);
            click(&mut app, 200, 220);
            assert_eq!(stacked(&app), [pause]);
            assert_eq!(shown_menu(app.world()).unwrap().widgets.focused(), None);
        }

        #[test]
        fn a_new_screen_under_the_options_closes_them() {
            let mut app = game_app();
            open_sub_screen(&mut app, &[CONTROLS_BUTTON]);
            let saving = ScreenMessage::SavingWorld;
            app.world_mut()
                .spawn((MessageScreen(saving), children![MessageLayer]));
            app.update();
            assert_eq!(stacked(&app), [Stacked::Message(saving)]);
            assert!(shown_menu(app.world()).is_some());
        }

        #[test]
        fn the_last_button_of_a_local_world_leaves_the_session() {
            let mut app = game_app();
            app.insert_resource(LocalServer {
                phase: LocalServerPhase::Running,
                origin: LocalWorldOrigin::Opened,
            });
            tap_escape(&mut app);
            assert_eq!(
                caption(&app, crate::pause_screen::LAST),
                "Save and Quit to Title"
            );
            click(&mut app, 150, 135);
            assert_eq!(app.should_exit(), None);
            assert!(!app.world().resource::<Messages<LeaveRequest>>().is_empty());
            let menu = shown_menu(app.world()).unwrap();
            assert!(!menu.widgets.get(crate::pause_screen::LAST).unwrap().active);
        }

        #[test]
        fn the_pause_screen_places_its_widgets() {
            let pause =
                pause_screen(GUI, corpus_language(), corpus_font(), "menu.returnToMenu").unwrap();
            let placed: Vec<(String, GuiRect)> = pause
                .iter()
                .map(|widget| (widget.caption.clone(), widget.rect()))
                .collect();
            let expected = [
                ("Game Menu", GuiRect::new(187, 40, 52, 9)),
                ("Back to Game", GuiRect::new(111, 80, 204, 20)),
                ("Options...", GuiRect::new(111, 104, 98, 20)),
                ("Save and Quit to Title", GuiRect::new(111, 128, 204, 20)),
            ]
            .map(|(caption, rect)| (caption.to_owned(), rect));
            assert_eq!(placed, expected);
        }

        fn hold_key(app: &mut App, key_code: KeyCode, logical_key: Key) {
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        }

        const CONTROLS_BUTTON: (i32, i32) = (250, 100);

        fn open_sub_screen(app: &mut App, path: &[(i32, i32)]) {
            tap_escape(app);
            click(app, 150, 110);
            for &(x, y) in path {
                click(app, x, y);
            }
        }
    }
}
