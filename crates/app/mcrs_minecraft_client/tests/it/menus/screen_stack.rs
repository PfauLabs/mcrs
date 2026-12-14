use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_gui_hud::GameModeSwitcher;
use mcrs_minecraft_gui_in_world::{PausePlugin, PauseScreen};
use mcrs_minecraft_gui_menu_draw::MenuDrawPlugin;
use mcrs_minecraft_gui_options::{OptionsPlugin, OptionsScreen};
use mcrs_minecraft_gui_primitives::gui_test_app::{
    click, grab_mode, menu_app, menu_app_without_assets, shown_menu, tap_escape,
};
use mcrs_minecraft_gui_primitives::gui_test_assets::{ATLAS, insert_gui_assets};
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_gui_session::{
    MessageLayer, MessageScreen, ScreenMessage, SessionScreensPlugin, TitlePlugin,
};
use mcrs_minecraft_gui_worlds::WorldsPlugin;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use time::UtcOffset;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stacked {
    Pause,
    Options,
    Message(ScreenMessage),
    Other,
}

const CONTROLS_BUTTON: (i32, i32) = (250, 100);

fn install_screens(app: &mut App) {
    app.add_plugins((
        MenuDrawPlugin,
        OptionsPlugin,
        PausePlugin,
        TitlePlugin,
        SessionScreensPlugin,
        WorldsPlugin {
            preselected_world: None,
            utc_offset: UtcOffset::UTC,
            singleplayer: true,
        },
    ))
    .init_resource::<ClientOptions>();
    app.world_mut().spawn(Player);
    app.update();
}

fn game_app() -> App {
    let mut app = menu_app();
    install_screens(&mut app);
    app
}

fn stacked(app: &App) -> Vec<Stacked> {
    let world = app.world();
    let screen = |entity: Entity| {
        let entity = world.entity(entity);
        if entity.contains::<PauseScreen>() {
            Stacked::Pause
        } else if entity.contains::<OptionsScreen>() {
            Stacked::Options
        } else if let Some(MessageScreen(message)) = entity.get::<MessageScreen>() {
            Stacked::Message(*message)
        } else {
            Stacked::Other
        }
    };
    world.resource::<ScreenStack>().iter().map(screen).collect()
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

fn open_sub_screen(app: &mut App, path: &[(i32, i32)]) {
    tap_escape(app);
    click(app, 150, 110);
    for &(x, y) in path {
        click(app, x, y);
    }
}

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
    let mut app = menu_app_without_assets();
    install_screens(&mut app);
    let language = ClientLanguage::load(ResourceSet::corpus().unwrap().files()).unwrap();
    tap_escape(&mut app);
    assert_eq!(stacked(&app), [Stacked::Pause]);
    assert!(shown_menu(app.world()).is_none());

    insert_gui_assets(app.world_mut(), &ATLAS);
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
