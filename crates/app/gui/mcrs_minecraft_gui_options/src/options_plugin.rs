use bevy::input::InputSystems;
use bevy::prelude::*;
use mcrs_minecraft_client_options::ClientOptions;

use crate::accessibility_settings_screen::AccessibilitySettingsScreen;
use crate::controls_screen::ControlsScreen;
use crate::key_binds_screen::{
    KeyBindsScreen, capture_key_bind, follow_key_binds_screen, lay_out_key_binds_screen,
    listening_for_key_bind,
};
use crate::language_screen::{
    LanguageCatalog, LanguageScreen, catalog_undiscovered, discover_language_catalog,
    follow_language_screen, lay_out_language_screen,
};
use crate::mouse_settings_screen::MouseSettingsScreen;
use crate::option_screen::{OptionScreen, follow_option_screen, lay_out_option_screen};
use crate::options_screen::OptionsScreen;
use crate::sound_options_screen::SoundOptionsScreen;
use crate::video_settings_screen::{VideoSettingsScreen, ctrl_wheel_gui_scale};
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_menu::MenuEvent;
use mcrs_minecraft_gui_menu::MenuInputSystems;
use mcrs_minecraft_gui_menu::spawned_without_menu;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::{GuiPhase, GuiPointerSystems};
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_gui_screen::despawn_without_entry;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MenuOptionsSystems;

pub struct OptionsPlugin;

impl Plugin for OptionsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LanguageCatalog>();
        add_option_screen::<OptionsScreen>(app);
        add_option_screen::<VideoSettingsScreen>(app);
        add_option_screen::<AccessibilitySettingsScreen>(app);
        add_option_screen::<ControlsScreen>(app);
        add_option_screen::<MouseSettingsScreen>(app);
        add_option_screen::<SoundOptionsScreen>(app);
        add_language_screen(app);
        add_key_binds_screen(app);
        app.add_systems(
            PreUpdate,
            ctrl_wheel_gui_scale
                .run_if(any_match_filter::<(With<VideoSettingsScreen>, With<TopScreen>)>)
                .in_set(MenuOptionsSystems)
                .after(InputSystems)
                .after(GuiPointerSystems)
                .before(MenuInputSystems),
        );
    }
}

fn option_lays_out<K: OptionScreen>() -> impl SystemCondition<()> {
    resource_exists::<GuiAtlasLayout>
        .and_then(resource_exists::<ClientLanguage>)
        .and_then(
            any_match_filter::<Added<K>>
                .or_else(resource_changed::<GuiSize>)
                .or_else(resource_changed::<ClientOptions>)
                .or_else(resource_changed::<ClientLanguage>),
        )
}

fn language_lays_out() -> impl SystemCondition<()> {
    resource_exists::<GuiAtlasLayout>
        .and_then(resource_exists::<ClientLanguage>)
        .and_then(
            any_match_filter::<Added<LanguageScreen>>
                .or_else(resource_changed::<GuiSize>)
                .or_else(resource_changed::<ClientOptions>)
                .or_else(resource_changed::<ClientLanguage>)
                .or_else(resource_changed::<LanguageCatalog>),
        )
}

fn key_binds_lays_out() -> impl SystemCondition<()> {
    resource_exists::<GuiAtlasLayout>
        .and_then(resource_exists::<ClientLanguage>)
        .and_then(
            any_match_filter::<Changed<KeyBindsScreen>>
                .or_else(resource_changed::<GuiSize>)
                .or_else(resource_changed::<ClientOptions>)
                .or_else(resource_changed::<ClientLanguage>),
        )
}

fn add_option_screen<K: OptionScreen>(app: &mut App) {
    app.add_observer(despawn_without_entry::<K>)
        .add_systems(
            PreUpdate,
            (
                lay_out_option_screen::<K>
                    .run_if(option_lays_out::<K>())
                    .after(GuiPointerSystems)
                    .after(ctrl_wheel_gui_scale)
                    .before(MenuInputSystems),
                follow_option_screen::<K>
                    .run_if(on_message::<MenuEvent>)
                    .in_set(MenuOptionsSystems)
                    .after(MenuInputSystems),
            ),
        )
        .add_systems(
            PostUpdate,
            lay_out_option_screen::<K>
                .run_if(spawned_without_menu::<K>())
                .before(GuiPhase::Draw),
        );
}

fn add_language_screen(app: &mut App) {
    app.add_observer(despawn_without_entry::<LanguageScreen>)
        .add_systems(
            PreUpdate,
            (
                discover_language_catalog
                    .run_if(any_with_component::<LanguageScreen>.and_then(catalog_undiscovered))
                    .before(lay_out_language_screen),
                lay_out_language_screen
                    .run_if(language_lays_out())
                    .after(GuiPointerSystems)
                    .before(MenuInputSystems),
                follow_language_screen
                    .run_if(on_message::<MenuEvent>)
                    .in_set(MenuOptionsSystems)
                    .after(MenuInputSystems),
            ),
        )
        .add_systems(
            PostUpdate,
            lay_out_language_screen
                .run_if(spawned_without_menu::<LanguageScreen>())
                .before(GuiPhase::Draw),
        );
}

fn add_key_binds_screen(app: &mut App) {
    app.add_observer(despawn_without_entry::<KeyBindsScreen>)
        .add_systems(
            PreUpdate,
            (
                capture_key_bind
                    .run_if(listening_for_key_bind)
                    .in_set(MenuOptionsSystems)
                    .after(InputSystems)
                    .before(MenuInputSystems),
                lay_out_key_binds_screen
                    .run_if(key_binds_lays_out())
                    .after(GuiPointerSystems)
                    .after(capture_key_bind)
                    .before(MenuInputSystems),
                follow_key_binds_screen
                    .run_if(on_message::<MenuEvent>)
                    .in_set(MenuOptionsSystems)
                    .after(MenuInputSystems),
            ),
        )
        .add_systems(
            PostUpdate,
            lay_out_key_binds_screen
                .run_if(spawned_without_menu::<KeyBindsScreen>())
                .before(GuiPhase::Draw),
        );
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
    use bevy::input::touch::TouchPhase;
    use bevy::window::PrimaryWindow;
    use mcrs_minecraft_client_jar::LocalAssetIndex;
    use mcrs_minecraft_client_options::{
        AttackIndicatorMode, BindKey, KeyBindAction, KeyBinds, LanguageCode, ParticleLevel,
    };
    use mcrs_minecraft_client_widget::{Widget, WidgetValue};
    use mcrs_minecraft_gui_geometry::GuiRect;
    use mcrs_minecraft_gui_primitives::gui_test_app::{
        caption, click, menu_app, press, shown_menu, tap_escape,
    };
    use mcrs_minecraft_gui_primitives::gui_test_assets::{GUI, corpus_font, corpus_language};
    use mcrs_minecraft_gui_screen::ScreenStack;
    use mcrs_minecraft_widget_kernel::WidgetId;

    use super::*;
    use crate::accessibility_settings_screen::{self, accessibility_settings_screen};
    use crate::controls_screen::{self, ControlsScreen, controls_screen};
    use crate::key_binds_screen;
    use crate::language_screen;
    use crate::mouse_settings_screen::{self, mouse_settings_screen};
    use crate::option_sub_screen;
    use crate::options_screen::{self, options_screen};
    use crate::sound_options_screen;
    use crate::video_settings_screen::{self, video_settings_screen};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Stacked {
        Options,
        VideoSettings,
        AccessibilitySettings,
        Controls,
        MouseSettings,
        SoundOptions,
        Language,
        KeyBinds,
    }

    fn stacked(app: &App) -> Vec<Stacked> {
        let world = app.world();
        let screen = |entity: Entity| {
            let entity = world.entity(entity);
            if entity.contains::<OptionsScreen>() {
                Stacked::Options
            } else if entity.contains::<VideoSettingsScreen>() {
                Stacked::VideoSettings
            } else if entity.contains::<AccessibilitySettingsScreen>() {
                Stacked::AccessibilitySettings
            } else if entity.contains::<ControlsScreen>() {
                Stacked::Controls
            } else if entity.contains::<SoundOptionsScreen>() {
                Stacked::SoundOptions
            } else if entity.contains::<LanguageScreen>() {
                Stacked::Language
            } else if entity.contains::<KeyBindsScreen>() {
                Stacked::KeyBinds
            } else {
                Stacked::MouseSettings
            }
        };
        world.resource::<ScreenStack>().iter().map(screen).collect()
    }

    fn options_app() -> App {
        let mut app = menu_app();
        app.add_plugins(OptionsPlugin)
            .init_resource::<ClientOptions>();
        app.world_mut().spawn(OptionsScreen);
        app.update();
        app
    }

    const VIDEO_BUTTON: (i32, i32) = (100, 100);
    const CONTROLS_BUTTON: (i32, i32) = (250, 100);
    const ACCESSIBILITY_BUTTON: (i32, i32) = (100, 120);
    const SOUNDS_BUTTON: (i32, i32) = (250, 120);
    const LANGUAGE_BUTTON: (i32, i32) = (100, 145);
    const FIRST_ROW_BUTTON: (i32, i32) = (100, 40);
    const KEY_BINDS_BUTTON: (i32, i32) = (260, 40);
    const DONE_BUTTON: (i32, i32) = (200, 220);

    fn open_sub_screen(app: &mut App, path: &[(i32, i32)]) {
        for &(x, y) in path {
            click(app, x, y);
        }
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

    fn ctrl_wheel(app: &mut App, y: f32) {
        hold_key(app, KeyCode::ControlLeft, Key::Control);
        wheel(app, y);
    }

    fn wheel(app: &mut App, y: f32) {
        app.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y,
            window: Entity::PLACEHOLDER,
            phase: TouchPhase::Moved,
        });
        app.update();
    }

    fn resize_window(app: &mut App, width: u32, height: u32) {
        app.world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>()
            .single_mut(app.world_mut())
            .unwrap()
            .resolution
            .set_physical_resolution(width, height);
        app.world_mut()
            .resource_mut::<GuiSize>()
            .map_unchanged(|size| &mut size.framebuffer)
            .set_if_neq(UVec2::new(width, height));
    }

    fn gui_scale(app: &App) -> (u32, String) {
        (
            app.world().resource::<ClientOptions>().gui_scale,
            caption(app, video_settings_screen::GUI_SCALE),
        )
    }

    fn click_widget(app: &mut App, widget: WidgetId) {
        let rect = shown_menu(app.world())
            .unwrap()
            .widgets
            .get(widget)
            .unwrap()
            .rect();
        click(app, rect.x + rect.width / 2, rect.y + rect.height / 2);
    }

    #[test]
    fn the_fov_slider_writes_the_options_and_its_caption_follows() {
        let mut app = options_app();
        assert_eq!(caption(&app, options_screen::FOV), "FOV: Normal");

        click(&mut app, 287, 39);
        assert_eq!(app.world().resource::<ClientOptions>().fov, 110);
        assert_eq!(caption(&app, options_screen::FOV), "FOV: Quake Pro");
    }

    #[test]
    fn the_widgets_sit_where_the_screens_place_them() {
        let language = corpus_language();
        let font = corpus_font();
        let options = options_screen(GUI, language, font, 70).unwrap();
        let defaults = ClientOptions::default();
        let video = video_settings_screen(GUI, language, font, &defaults, 2).unwrap();
        let accessibility = accessibility_settings_screen(GUI, language, font, &defaults).unwrap();
        let controls = controls_screen(GUI, language, font, &defaults).unwrap();
        let mouse_settings = mouse_settings_screen(GUI, language, font, &defaults).unwrap();
        let placed: Vec<(String, GuiRect)> = options[1..]
            .iter()
            .chain(&video[1..])
            .chain(&accessibility[1..])
            .chain(&controls)
            .chain(&mouse_settings)
            .map(|widget| (widget.caption.clone(), widget.rect()))
            .collect();
        let expected = [
            ("FOV: Normal", GuiRect::new(138, 29, 150, 20)),
            ("Video Settings...", GuiRect::new(59, 91, 150, 20)),
            ("Controls...", GuiRect::new(217, 91, 150, 20)),
            ("Accessibility Settings...", GuiRect::new(59, 115, 150, 20)),
            ("Music & Sounds...", GuiRect::new(217, 115, 150, 20)),
            ("Language...", GuiRect::new(59, 139, 150, 20)),
            ("Done", GuiRect::new(113, 214, 200, 20)),
            ("", GuiRect::new(0, 33, 427, 174)),
            ("Display", GuiRect::new(192, 37, 43, 17)),
            ("Max Framerate: 120 FPS", GuiRect::new(58, 55, 150, 20)),
            ("VSync: OFF", GuiRect::new(218, 55, 150, 20)),
            ("GUI Scale: Auto", GuiRect::new(58, 80, 150, 20)),
            ("Fullscreen: OFF", GuiRect::new(218, 80, 150, 20)),
            ("Brightness: Default", GuiRect::new(58, 105, 150, 20)),
            ("Quality & Performance", GuiRect::new(153, 148, 120, 17)),
            ("Render Distance: 32 Chunks", GuiRect::new(58, 166, 150, 20)),
            (
                "Simulation Distance: 12 Chunks",
                GuiRect::new(218, 166, 150, 20),
            ),
            ("Smooth Lighting: ON", GuiRect::new(58, 191, 150, 20)),
            ("Clouds: Fancy", GuiRect::new(218, 191, 150, 20)),
            ("Menu Background Blur: 5", GuiRect::new(58, 216, 150, 20)),
            ("Improved Fog: ON", GuiRect::new(218, 216, 150, 20)),
            ("Improved Transparency: OFF", GuiRect::new(58, 241, 150, 20)),
            ("View Bobbing: ON", GuiRect::new(218, 241, 150, 20)),
            ("Entity Shadows: ON", GuiRect::new(58, 266, 150, 20)),
            ("Particles: All", GuiRect::new(218, 266, 150, 20)),
            ("Cloud Distance: 128 Chunks", GuiRect::new(58, 291, 150, 20)),
            (
                "Attack Indicator: Crosshair",
                GuiRect::new(218, 291, 150, 20),
            ),
            ("Done", GuiRect::new(113, 214, 200, 20)),
            ("", GuiRect::new(0, 33, 427, 174)),
            ("Controls...", GuiRect::new(58, 37, 150, 20)),
            ("FOV Effects: 100%", GuiRect::new(58, 62, 150, 20)),
            ("Damage Tilt: 100%", GuiRect::new(218, 62, 150, 20)),
            ("Done", GuiRect::new(138, 214, 150, 20)),
            ("Controls", GuiRect::new(192, 12, 43, 9)),
            ("", GuiRect::new(0, 33, 427, 174)),
            ("Mouse Settings...", GuiRect::new(58, 37, 150, 20)),
            ("Key Binds...", GuiRect::new(218, 37, 150, 20)),
            ("Sneak: Hold", GuiRect::new(58, 62, 150, 20)),
            ("Sprint: Hold", GuiRect::new(218, 62, 150, 20)),
            ("Done", GuiRect::new(113, 214, 200, 20)),
            ("Mouse Settings", GuiRect::new(176, 12, 74, 9)),
            ("", GuiRect::new(0, 33, 427, 174)),
            ("Sensitivity: 100%", GuiRect::new(58, 37, 150, 20)),
            ("Done", GuiRect::new(113, 214, 200, 20)),
        ]
        .map(|(caption, rect)| (caption.to_owned(), rect));
        assert_eq!(placed, expected);
        assert!(video[1].scrollbar().is_some());
    }

    const VIDEO: &[(i32, i32)] = &[VIDEO_BUTTON];
    const ACCESSIBILITY: &[(i32, i32)] = &[ACCESSIBILITY_BUTTON];
    const CONTROLS: &[(i32, i32)] = &[CONTROLS_BUTTON];
    const MOUSE_SETTINGS: &[(i32, i32)] = &[CONTROLS_BUTTON, FIRST_ROW_BUTTON];

    type OptionChange = (
        &'static [(i32, i32)],
        &'static [(i32, i32)],
        fn(&mut ClientOptions),
        WidgetId,
        &'static str,
    );

    const OPTION_CHANGES: [OptionChange; 20] = [
        (
            VIDEO,
            &[(58, 60)],
            |o| o.max_framerate = 10,
            video_settings_screen::MAX_FRAMERATE,
            "Max Framerate: 10 FPS",
        ),
        (
            VIDEO,
            &[(207, 60)],
            |o| o.max_framerate = 260,
            video_settings_screen::MAX_FRAMERATE,
            "Max Framerate: Unlimited",
        ),
        (
            VIDEO,
            &[(58, 171)],
            |o| o.view_distance = Some(2),
            video_settings_screen::RENDER_DISTANCE,
            "Render Distance: 2 Chunks",
        ),
        (
            VIDEO,
            &[(58, 171), (207, 171)],
            |o| o.view_distance = Some(96),
            video_settings_screen::RENDER_DISTANCE,
            "Render Distance: 96 Chunks",
        ),
        (
            VIDEO,
            &[(260, 60)],
            |o| o.vsync = true,
            video_settings_screen::VSYNC,
            "VSync: ON",
        ),
        (
            VIDEO,
            &[(260, 85)],
            |o| o.fullscreen = true,
            video_settings_screen::FULLSCREEN,
            "Fullscreen: ON",
        ),
        (
            VIDEO,
            &[(58, 110)],
            |o| o.brightness = 0.0,
            video_settings_screen::BRIGHTNESS,
            "Brightness: Moody",
        ),
        (
            VIDEO,
            &[(207, 110)],
            |o| o.brightness = 1.0,
            video_settings_screen::BRIGHTNESS,
            "Brightness: Bright",
        ),
        (
            VIDEO,
            &[(100, 85)],
            |o| o.gui_scale = 1,
            video_settings_screen::GUI_SCALE,
            "GUI Scale: 1",
        ),
        (
            VIDEO,
            &[(100, 195)],
            |o| o.smooth_light = false,
            video_settings_screen::SMOOTH_LIGHTING,
            "Smooth Lighting: OFF",
        ),
        (
            VIDEO,
            &[(260, 195)],
            |o| o.clouds = false,
            video_settings_screen::CLOUDS,
            "Clouds: OFF",
        ),
        (
            ACCESSIBILITY,
            &[(58, 65)],
            |o| o.fov_effect_scale = 0.0,
            accessibility_settings_screen::FOV_EFFECTS,
            "FOV Effects: OFF",
        ),
        (
            ACCESSIBILITY,
            &[(133, 65)],
            |o| o.fov_effect_scale = 0.25,
            accessibility_settings_screen::FOV_EFFECTS,
            "FOV Effects: 25%",
        ),
        (
            ACCESSIBILITY,
            &[(58, 65), (207, 65)],
            |_| {},
            accessibility_settings_screen::FOV_EFFECTS,
            "FOV Effects: 100%",
        ),
        (
            ACCESSIBILITY,
            &[(218, 65)],
            |o| o.damage_tilt = 0.0,
            accessibility_settings_screen::DAMAGE_TILT,
            "Damage Tilt: OFF",
        ),
        (
            CONTROLS,
            &[(100, 65)],
            |o| o.toggle_sneak = true,
            controls_screen::SNEAK_MODE,
            "Sneak: Toggle",
        ),
        (
            CONTROLS,
            &[(260, 65)],
            |o| o.toggle_sprint = true,
            controls_screen::SPRINT_MODE,
            "Sprint: Toggle",
        ),
        (
            MOUSE_SETTINGS,
            &[(58, 40)],
            |o| o.sensitivity = 0.0,
            mouse_settings_screen::SENSITIVITY,
            "Sensitivity: *yawn*",
        ),
        (
            MOUSE_SETTINGS,
            &[(207, 40)],
            |o| o.sensitivity = 1.0,
            mouse_settings_screen::SENSITIVITY,
            "Sensitivity: HYPERSPEED!!!",
        ),
        (
            MOUSE_SETTINGS,
            &[(63, 40)],
            |o| o.sensitivity = (1.0 / 142.0_f64) as f32,
            mouse_settings_screen::SENSITIVITY,
            "Sensitivity: 1%",
        ),
    ];

    #[test]
    fn each_option_widget_writes_its_option_and_shows_the_new_value() {
        for (sub_screen, clicks, change, widget, shown) in OPTION_CHANGES {
            let mut app = options_app();
            open_sub_screen(&mut app, sub_screen);
            for &(x, y) in clicks {
                click(&mut app, x, y);
            }
            let mut expected = ClientOptions::default();
            change(&mut expected);
            let options = *app.world().resource::<ClientOptions>();
            assert_eq!((options, caption(&app, widget).as_str()), (expected, shown));
        }
    }

    #[test]
    fn improved_transparency_shows_after_the_list_scrolls_and_a_press_turns_it_on() {
        let mut app = options_app();
        open_sub_screen(&mut app, VIDEO);
        wheel(&mut app, -10.0);
        let shift = shown_menu(app.world())
            .unwrap()
            .widgets
            .get(option_sub_screen::LIST)
            .and_then(Widget::scroll_offset)
            .unwrap()
            .floor() as i32;
        let click_scrolled = |app: &mut App, widget: WidgetId| {
            let rect = shown_menu(app.world())
                .unwrap()
                .widgets
                .get(widget)
                .unwrap()
                .rect();
            click(
                app,
                rect.x + rect.width / 2,
                rect.y - shift + rect.height / 2,
            );
        };
        click_scrolled(&mut app, video_settings_screen::IMPROVED_TRANSPARENCY);
        click_scrolled(&mut app, video_settings_screen::VIEW_BOBBING);
        click_scrolled(&mut app, video_settings_screen::ENTITY_SHADOWS);
        click_scrolled(&mut app, video_settings_screen::PARTICLES);
        click_scrolled(&mut app, video_settings_screen::ATTACK_INDICATOR);
        let cloud_rect = shown_menu(app.world())
            .unwrap()
            .widgets
            .get(video_settings_screen::CLOUD_DISTANCE)
            .unwrap()
            .rect();
        click(&mut app, cloud_rect.x, cloud_rect.y - shift + 10);

        let options = *app.world().resource::<ClientOptions>();
        assert!(options.improved_transparency);
        assert!(!options.view_bobbing);
        assert!(!options.entity_shadows);
        assert_eq!(options.particles, ParticleLevel::Decreased);
        assert_eq!(options.attack_indicator, AttackIndicatorMode::Hotbar);
        assert_eq!(options.cloud_distance, 2);
        assert_eq!(
            caption(&app, video_settings_screen::IMPROVED_TRANSPARENCY),
            "Improved Transparency: ON"
        );
        assert_eq!(
            caption(&app, video_settings_screen::VIEW_BOBBING),
            "View Bobbing: OFF"
        );
        assert_eq!(
            caption(&app, video_settings_screen::ENTITY_SHADOWS),
            "Entity Shadows: OFF"
        );
        assert_eq!(
            caption(&app, video_settings_screen::PARTICLES),
            "Particles: Decreased"
        );
        assert_eq!(
            caption(&app, video_settings_screen::CLOUD_DISTANCE),
            "Cloud Distance: 2 Chunks"
        );
        assert_eq!(
            caption(&app, video_settings_screen::ATTACK_INDICATOR),
            "Attack Indicator: Hotbar"
        );
    }

    #[test]
    fn the_gui_scale_values_follow_the_window_of_each_change() {
        let mut app = options_app();
        open_sub_screen(&mut app, &[VIDEO_BUTTON]);
        resize_window(&mut app, 854, 480);
        let activations = [(); 3].map(|()| {
            click(&mut app, 100, 85);
            gui_scale(&app)
        });
        assert_eq!(
            activations,
            [
                (1, "GUI Scale: 1"),
                (2, "GUI Scale: 2"),
                (0, "GUI Scale: Auto")
            ]
            .map(|(value, text)| (value, text.to_owned()))
        );

        resize_window(&mut app, 1920, 1080);
        let framebuffer = app.world().resource::<GuiSize>().framebuffer;
        app.world_mut()
            .resource_mut::<GuiSize>()
            .set_if_neq(GuiSize {
                width: GUI.width,
                height: 150,
                scale: 1,
                framebuffer,
            });
        let list_offset = |app: &App| {
            let menu = shown_menu(app.world()).unwrap();
            menu.widgets
                .get(option_sub_screen::LIST)
                .and_then(Widget::scroll_offset)
        };
        wheel(&mut app, -1.0);
        assert!(list_offset(&app).is_some_and(|offset| offset > 0.0));
        ctrl_wheel(&mut app, -1.0);
        assert_eq!(list_offset(&app), Some(0.0));
        ctrl_wheel(&mut app, 1.0);
        assert_eq!(gui_scale(&app), (4, "GUI Scale: 4".to_owned()));
        hold_key(&mut app, KeyCode::ShiftLeft, Key::Shift);
        click(&mut app, 100, 85);
        assert_eq!(gui_scale(&app), (3, "GUI Scale: 3".to_owned()));
    }

    #[test]
    fn a_framebuffer_that_lowers_the_auto_scale_caps_the_shown_gui_scale() {
        let mut app = options_app();
        app.world_mut().resource_mut::<ClientOptions>().gui_scale = 3;
        open_sub_screen(&mut app, &[VIDEO_BUTTON]);
        fn shown_choice(app: &App) -> Option<WidgetValue<'_>> {
            shown_menu(app.world())
                .unwrap()
                .widgets
                .value(video_settings_screen::GUI_SCALE)
        }
        assert_eq!(shown_choice(&app), Some(WidgetValue::Choice(3)));
        resize_window(&mut app, 959, 720);
        app.update();
        assert_eq!(shown_choice(&app), Some(WidgetValue::Choice(2)));
    }

    #[test]
    fn a_wheel_scale_change_updates_the_open_cycle_button() {
        let mut app = options_app();
        open_sub_screen(&mut app, &[VIDEO_BUTTON]);
        resize_window(&mut app, 1920, 1080);
        ctrl_wheel(&mut app, -1.0);
        let stored = app.world().resource::<ClientOptions>().gui_scale;
        assert_ne!(stored, 0, "the wheel moved the scale off Auto");
        let menu = shown_menu(app.world()).unwrap();
        assert_eq!(
            menu.widgets.value(video_settings_screen::GUI_SCALE),
            Some(WidgetValue::Choice(stored as usize))
        );
    }

    #[test]
    fn a_new_gui_size_moves_the_widgets_and_keeps_the_focus() {
        let mut app = options_app();
        open_sub_screen(&mut app, &[VIDEO_BUTTON]);
        click(&mut app, 100, 85);
        let framebuffer = app.world().resource::<GuiSize>().framebuffer;
        app.world_mut()
            .resource_mut::<GuiSize>()
            .set_if_neq(GuiSize {
                width: 854,
                height: 480,
                scale: 1,
                framebuffer,
            });
        app.update();
        let menu = shown_menu(app.world()).unwrap();
        let gui_scale = menu.widgets.get(video_settings_screen::GUI_SCALE).unwrap();
        assert_eq!(
            (
                menu.widgets.focused(),
                gui_scale.rect(),
                gui_scale.caption.as_str()
            ),
            (
                Some(video_settings_screen::GUI_SCALE),
                GuiRect::new(272, 80, 150, 20),
                "GUI Scale: 1"
            )
        );
    }

    #[test]
    fn the_fullscreen_button_shows_a_change_from_the_key_and_inverts_the_stored_value() {
        let mut app = options_app();
        open_sub_screen(&mut app, &[VIDEO_BUTTON]);
        app.world_mut()
            .resource_mut::<ClientOptions>()
            .map_unchanged(|resource| &mut resource.fullscreen)
            .set_if_neq(true);
        app.update();
        let shown = caption(&app, video_settings_screen::FULLSCREEN);
        click(&mut app, 260, 85);
        assert_eq!(
            (
                shown.as_str(),
                app.world().resource::<ClientOptions>().fullscreen,
                caption(&app, video_settings_screen::FULLSCREEN).as_str()
            ),
            ("Fullscreen: ON", false, "Fullscreen: OFF")
        );
    }

    #[test]
    fn controls_and_mouse_settings_close_to_the_screen_that_opened_them() {
        type Step = fn(&mut App);
        let open_mouse_settings: Step = |app| click(app, FIRST_ROW_BUTTON.0, FIRST_ROW_BUTTON.1);
        let done: Step = |app| click(app, DONE_BUTTON.0, DONE_BUTTON.1);
        let cases: [(&[(i32, i32)], &[Stacked], _, Step); 2] = [
            (
                &[CONTROLS_BUTTON],
                &[Stacked::Options],
                options_screen::CONTROLS,
                tap_escape,
            ),
            (
                &[ACCESSIBILITY_BUTTON, FIRST_ROW_BUTTON],
                &[Stacked::Options, Stacked::AccessibilitySettings],
                accessibility_settings_screen::CONTROLS,
                done,
            ),
        ];
        for (path, opener, opener_button, close_controls) in cases {
            let mut app = options_app();
            open_sub_screen(&mut app, path);
            let shown = |app: &App| {
                let menu = shown_menu(app.world()).unwrap();
                (stacked(app), menu.widgets.focused())
            };
            let mut seen = vec![shown(&app)];
            for step in [
                open_mouse_settings,
                tap_escape,
                open_mouse_settings,
                done,
                close_controls,
            ] {
                step(&mut app);
                seen.push(shown(&app));
            }
            let mouse_settings = Some(controls_screen::MOUSE_SETTINGS);
            let with = |kinds: &[Stacked]| [opener, kinds].concat();
            assert_eq!(
                seen,
                [
                    (with(&[Stacked::Controls]), None),
                    (with(&[Stacked::Controls, Stacked::MouseSettings]), None),
                    (with(&[Stacked::Controls]), mouse_settings),
                    (with(&[Stacked::Controls, Stacked::MouseSettings]), None),
                    (with(&[Stacked::Controls]), mouse_settings),
                    (opener.to_vec(), Some(opener_button)),
                ]
            );
        }
    }

    fn temp_asset_index(name: &str) -> (PathBuf, LocalAssetIndex) {
        let dir =
            std::env::temp_dir().join(format!("mcrs_gui_options-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let ru_hash = "6daa46d0e8f5cbaa19d34002cb291ffc48a2a220";
        let de_hash = "11223344556677889900aabbccddeeff00112233";
        let index_json = format!(
            concat!(
                "{{\"objects\":{{",
                "\"minecraft/lang/ru_ru.json\":{{\"hash\":\"{ru_hash}\",\"size\":120}},",
                "\"minecraft/lang/de_de.json\":{{\"hash\":\"{de_hash}\",\"size\":60}}",
                "}}}}"
            ),
            ru_hash = ru_hash,
            de_hash = de_hash
        );
        let write = |rel: &str, bytes: &[u8]| {
            let full = dir.join(rel);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, bytes).unwrap();
        };
        write("indexes/36.json", index_json.as_bytes());
        write(
            &format!("objects/{}/{ru_hash}", &ru_hash[..2]),
            concat!(
                "{",
                "\"language.name\":\"Русский\",",
                "\"language.region\":\"Россия\",",
                "\"options.title\":\"Настройки\",",
                "\"options.language.title\":\"Язык\",",
                "\"gui.done\":\"Готово\"",
                "}"
            )
            .as_bytes(),
        );
        write(
            &format!("objects/{}/{de_hash}", &de_hash[..2]),
            br#"{"language.name":"Deutsch","language.region":"Deutschland"}"#,
        );
        let index = LocalAssetIndex::from_root(&dir, "36.json").unwrap();
        (dir, index)
    }

    #[test]
    fn language_screen_lists_en_us_plus_discovered_languages_and_updates_option() {
        let (dir, index) = temp_asset_index("lang_screen");
        let mut app = options_app();
        app.insert_resource(LanguageCatalog::from_index(Some(index)));
        click(&mut app, LANGUAGE_BUTTON.0, LANGUAGE_BUTTON.1);
        assert_eq!(stacked(&app), [Stacked::Options, Stacked::Language]);

        let codes: Vec<&str> = app
            .world()
            .resource::<LanguageCatalog>()
            .entries()
            .iter()
            .map(|entry| entry.code.as_str())
            .collect();
        assert_eq!(codes, ["en_us", "de_de", "ru_ru"]);
        let labels: Vec<&str> = app
            .world()
            .resource::<LanguageCatalog>()
            .entries()
            .iter()
            .map(|entry| entry.label.as_str())
            .collect();
        assert_eq!(
            labels,
            [
                "English (United States)",
                "Deutsch (Deutschland)",
                "Русский (Россия)"
            ]
        );

        let ru_row_y = {
            let menu = shown_menu(app.world()).unwrap();
            let list_widget = menu.widgets.get(language_screen::LIST).unwrap();
            let mcrs_minecraft_client_widget::WidgetKind::SelectionList(list) = list_widget.kind()
            else {
                panic!("expected SelectionList");
            };
            let rect = list.row_rect(list_widget.rect(), 2).unwrap();
            rect.y + rect.height / 2
        };
        click(&mut app, 213, ru_row_y);
        assert_eq!(
            app.world().resource::<ClientOptions>().language,
            LanguageCode::parse("ru_ru").unwrap()
        );
        assert_eq!(
            app.world()
                .resource::<ClientLanguage>()
                .get("options.title"),
            "Настройки"
        );
        assert_eq!(caption(&app, option_sub_screen::TITLE), "Язык");
        assert_eq!(caption(&app, option_sub_screen::DONE), "Готово");
        assert_eq!(
            language_screen::selected_row_index(shown_menu(app.world()).unwrap()),
            Some(2)
        );

        click(&mut app, DONE_BUTTON.0, DONE_BUTTON.1);
        assert_eq!(stacked(&app), [Stacked::Options]);
        assert_eq!(caption(&app, options_screen::TITLE), "Настройки");

        click(&mut app, LANGUAGE_BUTTON.0, LANGUAGE_BUTTON.1);
        let en_row_y = {
            let menu = shown_menu(app.world()).unwrap();
            let list_widget = menu.widgets.get(language_screen::LIST).unwrap();
            let mcrs_minecraft_client_widget::WidgetKind::SelectionList(list) = list_widget.kind()
            else {
                panic!("expected SelectionList");
            };
            let rect = list.row_rect(list_widget.rect(), 0).unwrap();
            rect.y + rect.height / 2
        };
        click(&mut app, 213, en_row_y);
        assert_eq!(
            app.world().resource::<ClientOptions>().language,
            LanguageCode::EN_US
        );
        assert_eq!(
            app.world()
                .resource::<ClientLanguage>()
                .get("options.title"),
            "Options"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_language_falls_back_to_base_on_missing_or_corrupt_overlay() {
        let dir =
            std::env::temp_dir().join(format!("mcrs_gui_options-{}-fallback", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let ru_hash = "6daa46d0e8f5cbaa19d34002cb291ffc48a2a220";
        let missing_hash = "22334455667788990011aabbccddeeff00112233";
        let corrupt_hash = "33445566778899001122aabbccddeeff00112233";
        let write = |rel: &str, bytes: &[u8]| {
            let full = dir.join(rel);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, bytes).unwrap();
        };
        let index_json = format!(
            concat!(
                "{{\"objects\":{{",
                "\"minecraft/lang/ru_ru.json\":{{\"hash\":\"{ru_hash}\",\"size\":40}},",
                "\"minecraft/lang/fr_fr.json\":{{\"hash\":\"{missing_hash}\",\"size\":40}},",
                "\"minecraft/lang/es_es.json\":{{\"hash\":\"{corrupt_hash}\",\"size\":12}}",
                "}}}}"
            ),
            ru_hash = ru_hash,
            missing_hash = missing_hash,
            corrupt_hash = corrupt_hash
        );
        write("indexes/36.json", index_json.as_bytes());
        write(
            &format!("objects/{}/{ru_hash}", &ru_hash[..2]),
            r#"{"options.title":"Настройки"}"#.as_bytes(),
        );
        write(
            &format!("objects/{}/{corrupt_hash}", &corrupt_hash[..2]),
            b"{ not json }",
        );
        let index = LocalAssetIndex::from_root(&dir, "36.json").unwrap();
        let ru = LanguageCode::parse("ru_ru").unwrap();
        let missing = LanguageCode::parse("fr_fr").unwrap();
        let corrupt = LanguageCode::parse("es_es").unwrap();

        let mut app = options_app();
        {
            let mut language = app.world_mut().resource_mut::<ClientLanguage>();
            assert!(language_screen::apply_language(
                ru,
                Some(&index),
                &mut language
            ));
            assert_eq!(language.get("options.title"), "Настройки");
            assert!(!language_screen::apply_language(
                missing,
                Some(&index),
                &mut language
            ));
            assert_eq!(language.get("options.title"), "Options");

            assert!(language_screen::apply_language(
                ru,
                Some(&index),
                &mut language
            ));
            assert_eq!(language.get("options.title"), "Настройки");
            assert!(!language_screen::apply_language(
                corrupt,
                Some(&index),
                &mut language
            ));
            assert_eq!(language.get("options.title"), "Options");

            assert!(language_screen::apply_language(
                ru,
                Some(&index),
                &mut language
            ));
            assert_eq!(language.get("options.title"), "Настройки");
            assert!(!language_screen::apply_language(ru, None, &mut language));
            assert_eq!(language.get("options.title"), "Options");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sound_options_and_key_binds_update_client_options() {
        let mut app = options_app();
        open_sub_screen(&mut app, &[SOUNDS_BUTTON]);
        assert_eq!(stacked(&app), [Stacked::Options, Stacked::SoundOptions]);

        let master_rect = shown_menu(app.world())
            .unwrap()
            .widgets
            .get(sound_options_screen::MASTER)
            .unwrap()
            .rect();
        click(&mut app, master_rect.x, master_rect.y + 10);
        assert_eq!(
            app.world().resource::<ClientOptions>().sound_volumes.master,
            0.0
        );
        assert_eq!(
            caption(&app, sound_options_screen::MASTER),
            "Master Volume: OFF"
        );

        let music_rect = shown_menu(app.world())
            .unwrap()
            .widgets
            .get(sound_options_screen::MUSIC)
            .unwrap()
            .rect();
        click(
            &mut app,
            music_rect.x + music_rect.width / 2,
            music_rect.y + 10,
        );
        let music = app.world().resource::<ClientOptions>().sound_volumes.music;
        assert!((music - 0.5).abs() < 0.05, "music={music}");
        assert!(caption(&app, sound_options_screen::MUSIC).starts_with("Music: "));

        click(&mut app, DONE_BUTTON.0, DONE_BUTTON.1);
        assert_eq!(stacked(&app), [Stacked::Options]);

        open_sub_screen(&mut app, &[CONTROLS_BUTTON, KEY_BINDS_BUTTON]);
        assert_eq!(
            stacked(&app),
            [Stacked::Options, Stacked::Controls, Stacked::KeyBinds]
        );
        let forward_btn = key_binds_screen::bind_widget(KeyBindAction::Forward);
        let forward_reset = key_binds_screen::reset_widget(KeyBindAction::Forward);
        let back_btn = key_binds_screen::bind_widget(KeyBindAction::Back);

        assert_eq!(caption(&app, forward_btn), "Walk Forward: W");
        click_widget(&mut app, forward_btn);
        assert_eq!(caption(&app, forward_btn), "Walk Forward: > W <");

        tap_escape(&mut app);
        assert_eq!(
            stacked(&app),
            [Stacked::Options, Stacked::Controls, Stacked::KeyBinds]
        );
        assert_eq!(caption(&app, forward_btn), "Walk Forward: W");
        assert_eq!(
            app.world().resource::<ClientOptions>().key_binds.forward,
            BindKey::KeyW
        );

        click_widget(&mut app, forward_btn);
        press(
            &mut app,
            KeyCode::KeyI,
            Key::Character("i".into()),
            Some("i"),
        );
        assert_eq!(
            app.world().resource::<ClientOptions>().key_binds.forward,
            BindKey::KeyI
        );
        assert_eq!(caption(&app, forward_btn), "Walk Forward: I");

        click_widget(&mut app, forward_reset);
        assert_eq!(
            app.world().resource::<ClientOptions>().key_binds.forward,
            BindKey::KeyW
        );
        assert_eq!(caption(&app, forward_btn), "Walk Forward: W");

        click_widget(&mut app, forward_btn);
        press(
            &mut app,
            KeyCode::KeyI,
            Key::Character("i".into()),
            Some("i"),
        );
        click_widget(&mut app, back_btn);
        press(
            &mut app,
            KeyCode::KeyK,
            Key::Character("k".into()),
            Some("k"),
        );
        assert_eq!(
            app.world().resource::<ClientOptions>().key_binds.back,
            BindKey::KeyK
        );

        click_widget(&mut app, key_binds_screen::RESET_ALL);
        assert_eq!(
            app.world().resource::<ClientOptions>().key_binds,
            KeyBinds::default()
        );

        tap_escape(&mut app);
        assert_eq!(stacked(&app), [Stacked::Options, Stacked::Controls]);
    }
}
