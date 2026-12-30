use bevy::input::InputSystems;
use bevy::prelude::*;
use mcrs_minecraft_client_options::ClientOptions;

use crate::accessibility_settings_screen::AccessibilitySettingsScreen;
use crate::controls_screen::ControlsScreen;
use crate::mouse_settings_screen::MouseSettingsScreen;
use crate::option_screen::{OptionScreen, follow_option_screen, lay_out_option_screen};
use crate::options_screen::OptionsScreen;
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
        add_option_screen::<OptionsScreen>(app);
        add_option_screen::<VideoSettingsScreen>(app);
        add_option_screen::<AccessibilitySettingsScreen>(app);
        add_option_screen::<ControlsScreen>(app);
        add_option_screen::<MouseSettingsScreen>(app);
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

#[cfg(test)]
mod tests {
    use bevy::input::keyboard::Key;
    use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
    use bevy::input::touch::TouchPhase;
    use bevy::window::PrimaryWindow;
    use mcrs_minecraft_client_options::BlendRadius;
    use mcrs_minecraft_client_widget::{Widget, WidgetValue};
    use mcrs_minecraft_gui_fixtures::gui_test_app::{
        caption, click, key_down, menu_app, shown_menu, tap_escape,
    };
    use mcrs_minecraft_gui_fixtures::gui_test_assets::GUI;
    use mcrs_minecraft_gui_geometry::GuiRect;
    use mcrs_minecraft_gui_screen::ScreenStack;
    use mcrs_minecraft_widget_kernel::WidgetId;

    use super::*;
    use crate::accessibility_settings_screen;
    use crate::controls_screen::{self, ControlsScreen};
    use crate::mouse_settings_screen;
    use crate::option_sub_screen;
    use crate::options_screen;
    use crate::video_settings_screen;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Stacked {
        Options,
        VideoSettings,
        AccessibilitySettings,
        Controls,
        MouseSettings,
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
    const FIRST_ROW_BUTTON: (i32, i32) = (100, 40);
    const DONE_BUTTON: (i32, i32) = (200, 220);

    fn open_sub_screen(app: &mut App, path: &[(i32, i32)]) {
        for &(x, y) in path {
            click(app, x, y);
        }
    }

    fn ctrl_wheel(app: &mut App, y: f32) {
        key_down(app, KeyCode::ControlLeft, Key::Control);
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

    fn the_fov_slider_writes_the_options_and_its_caption_follows() {
        let mut app = options_app();
        assert_eq!(caption(&app, options_screen::FOV), "FOV: Normal");

        click(&mut app, 287, 39);
        assert_eq!(app.world().resource::<ClientOptions>().fov, 110);
        assert_eq!(caption(&app, options_screen::FOV), "FOV: Quake Pro");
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

    const OPTION_CHANGES: [OptionChange; 19] = [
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
            &[(218, 171)],
            |o| o.view_distance = Some(2),
            video_settings_screen::RENDER_DISTANCE,
            "Render Distance: 2 Chunks",
        ),
        (
            VIDEO,
            &[(218, 171), (367, 171)],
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
            &[(260, 195)],
            |o| o.smooth_light = false,
            video_settings_screen::SMOOTH_LIGHTING,
            "Smooth Lighting: OFF",
        ),
        (
            VIDEO,
            &[(58, 171)],
            |o| o.biome_blend_radius = BlendRadius::try_from(0).unwrap(),
            video_settings_screen::BIOME_BLEND,
            "Biome Blend: OFF (Fastest)",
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
            CONTROLS,
            &[(100, 65)],
            |o| o.operator_items_tab = true,
            controls_screen::OPERATOR_ITEMS_TAB,
            "Operator Items Tab: ON",
        ),
        (
            ACCESSIBILITY,
            &[(65, 95)],
            |o| o.high_contrast_block_outline = true,
            accessibility_settings_screen::HIGH_CONTRAST_BLOCK_OUTLINE,
            "High Contrast Block Outlines: ON",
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

    fn improved_transparency_shows_after_the_list_scrolls_and_a_press_turns_it_on() {
        let mut app = options_app();
        open_sub_screen(&mut app, VIDEO);
        wheel(&mut app, -10.0);
        click(&mut app, 100, 160);
        assert_eq!(
            (
                app.world().resource::<ClientOptions>().clouds,
                caption(&app, video_settings_screen::CLOUDS).as_str(),
            ),
            (false, "Clouds: OFF")
        );
        click(&mut app, 260, 190);
        assert_eq!(
            (
                app.world()
                    .resource::<ClientOptions>()
                    .improved_transparency,
                caption(&app, video_settings_screen::IMPROVED_TRANSPARENCY).as_str(),
            ),
            (true, "Improved Transparency: ON")
        );
    }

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
        key_down(&mut app, KeyCode::ShiftLeft, Key::Shift);
        click(&mut app, 100, 85);
        assert_eq!(gui_scale(&app), (3, "GUI Scale: 3".to_owned()));
    }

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

    #[test]
    fn the_option_screens_write_and_show_their_options_and_close_to_their_openers() {
        the_fov_slider_writes_the_options_and_its_caption_follows();
        each_option_widget_writes_its_option_and_shows_the_new_value();
        improved_transparency_shows_after_the_list_scrolls_and_a_press_turns_it_on();
        the_gui_scale_values_follow_the_window_of_each_change();
        a_framebuffer_that_lowers_the_auto_scale_caps_the_shown_gui_scale();
        a_new_gui_size_moves_the_widgets_and_keeps_the_focus();
        the_fullscreen_button_shows_a_change_from_the_key_and_inverts_the_stored_value();
        controls_and_mouse_settings_close_to_the_screen_that_opened_them();
    }
}
