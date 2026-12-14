#![expect(
    clippy::unwrap_used,
    reason = "test support reports a failure by panicking"
)]

use std::time::Duration;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::MouseButtonInput;
use bevy::input::{ButtonState, InputPlugin};
use bevy::math::{IVec2, UVec2};
use bevy::prelude::*;
use bevy::time::Real;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_menu::{Menu, MenuPlugin};
use mcrs_minecraft_gui_scene::{GuiConfig, GuiPointer, GuiSize};
use mcrs_minecraft_gui_screen::{GuiScreenPlugin, TopScreen, WorldShown};
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use mcrs_minecraft_widget_kernel::WidgetId;

use crate::gui_test_assets::{self, ATLAS, GUI};

pub fn menu_app() -> App {
    let mut app = menu_app_without_assets();
    app.insert_resource(ClientLanguage::load(ResourceSet::corpus().unwrap().files()).unwrap());
    gui_test_assets::insert_gui_assets(app.world_mut(), &ATLAS);
    app
}

pub fn menu_app_without_assets() -> App {
    let mut app = App::new();
    app.add_plugins((InputPlugin, GuiScreenPlugin, MenuPlugin))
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
            framebuffer: UVec2::new(1280, 720),
        })
        .insert_resource(GuiPointer::default())
        .insert_resource(WorldShown::Shown)
        .init_resource::<Time<Real>>();
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app
}

pub fn tap_escape(app: &mut App) {
    press(app, KeyCode::Escape, Key::Escape, None);
}

pub fn click(app: &mut App, x: i32, y: i32) {
    app.world_mut()
        .resource_mut::<GuiPointer>()
        .set_if_neq(GuiPointer::new(IVec2::new(x, y).as_dvec2()));
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }
}

pub fn press(app: &mut App, key_code: KeyCode, logical_key: Key, text: Option<&str>) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: logical_key.clone(),
            state,
            text: text
                .filter(|_| state == ButtonState::Pressed)
                .map(Into::into),
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }
}

pub fn type_text(app: &mut App, text: &str) {
    for letter in text.chars() {
        let letter = letter.to_string();
        let key = Key::Character(letter.as_str().into());
        press(app, KeyCode::KeyA, key, Some(&letter));
    }
}

pub fn advance(app: &mut App, ms: u64) {
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .update_with_duration(Duration::from_millis(ms));
    app.update();
}

pub fn grab_mode(app: &mut App) -> CursorGrabMode {
    app.world_mut()
        .query_filtered::<&CursorOptions, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap()
        .grab_mode
}

#[must_use]
pub fn shown_menu(world: &World) -> Option<&Menu> {
    world
        .try_query_filtered::<&Menu, With<TopScreen>>()?
        .single(world)
        .ok()
}

#[must_use]
pub fn caption(app: &App, widget: WidgetId) -> String {
    let menu = shown_menu(app.world()).unwrap();
    menu.widgets.get(widget).unwrap().caption.clone()
}

pub fn drained<M: Message>(app: &mut App) -> Vec<M> {
    app.world_mut()
        .resource_mut::<Messages<M>>()
        .drain()
        .collect()
}
