use bevy::input::ButtonState;
use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_options::{BindKey, ClientOptions, KeyBindAction, KeyBinds, KeyLabel};
use mcrs_minecraft_client_widget::{GuiInput, Overflow, Widget, WidgetKind};
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_geometry::{BUTTON_GAP, BUTTON_HEIGHT, BUTTON_WIDTH, GuiExtent, GuiRect};
use mcrs_minecraft_gui_layout::{Child, HeaderContentFooter, LayoutCell, Stack, text_line_extent};
use mcrs_minecraft_gui_menu::{Menu, MenuEvent, MenuEventKind, option_caption, widgets_of};
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_scene::{GuiPointer, GuiSize, gui_clock};
use mcrs_minecraft_gui_screen::{EscapeRule, ScreenEntry, ScreenStack, TopScreen, WorldPause};
use mcrs_minecraft_widget_kernel::{WidgetEvent, WidgetId};

use crate::option_sub_screen::{self, OptionList};

pub(crate) const RESET_ALL: WidgetId = WidgetId(3);
const CATEGORY_ID_BASE: u32 = 10;
const BIND_ID_BASE: u32 = 100;
const RESET_ID_BASE: u32 = 200;

const KEY_CODE_MAP: &[(KeyCode, BindKey)] = &[
    (KeyCode::KeyA, BindKey::KeyA),
    (KeyCode::KeyB, BindKey::KeyB),
    (KeyCode::KeyC, BindKey::KeyC),
    (KeyCode::KeyD, BindKey::KeyD),
    (KeyCode::KeyE, BindKey::KeyE),
    (KeyCode::KeyF, BindKey::KeyF),
    (KeyCode::KeyG, BindKey::KeyG),
    (KeyCode::KeyH, BindKey::KeyH),
    (KeyCode::KeyI, BindKey::KeyI),
    (KeyCode::KeyJ, BindKey::KeyJ),
    (KeyCode::KeyK, BindKey::KeyK),
    (KeyCode::KeyL, BindKey::KeyL),
    (KeyCode::KeyM, BindKey::KeyM),
    (KeyCode::KeyN, BindKey::KeyN),
    (KeyCode::KeyO, BindKey::KeyO),
    (KeyCode::KeyP, BindKey::KeyP),
    (KeyCode::KeyQ, BindKey::KeyQ),
    (KeyCode::KeyR, BindKey::KeyR),
    (KeyCode::KeyS, BindKey::KeyS),
    (KeyCode::KeyT, BindKey::KeyT),
    (KeyCode::KeyU, BindKey::KeyU),
    (KeyCode::KeyV, BindKey::KeyV),
    (KeyCode::KeyW, BindKey::KeyW),
    (KeyCode::KeyX, BindKey::KeyX),
    (KeyCode::KeyY, BindKey::KeyY),
    (KeyCode::KeyZ, BindKey::KeyZ),
    (KeyCode::Digit0, BindKey::Digit0),
    (KeyCode::Digit1, BindKey::Digit1),
    (KeyCode::Digit2, BindKey::Digit2),
    (KeyCode::Digit3, BindKey::Digit3),
    (KeyCode::Digit4, BindKey::Digit4),
    (KeyCode::Digit5, BindKey::Digit5),
    (KeyCode::Digit6, BindKey::Digit6),
    (KeyCode::Digit7, BindKey::Digit7),
    (KeyCode::Digit8, BindKey::Digit8),
    (KeyCode::Digit9, BindKey::Digit9),
    (KeyCode::F1, BindKey::F1),
    (KeyCode::F2, BindKey::F2),
    (KeyCode::F3, BindKey::F3),
    (KeyCode::F4, BindKey::F4),
    (KeyCode::F5, BindKey::F5),
    (KeyCode::F6, BindKey::F6),
    (KeyCode::F7, BindKey::F7),
    (KeyCode::F8, BindKey::F8),
    (KeyCode::F9, BindKey::F9),
    (KeyCode::F10, BindKey::F10),
    (KeyCode::F11, BindKey::F11),
    (KeyCode::F12, BindKey::F12),
    (KeyCode::Space, BindKey::Space),
    (KeyCode::Tab, BindKey::Tab),
    (KeyCode::Enter, BindKey::Enter),
    (KeyCode::Backspace, BindKey::Backspace),
    (KeyCode::Delete, BindKey::Delete),
    (KeyCode::Insert, BindKey::Insert),
    (KeyCode::Home, BindKey::Home),
    (KeyCode::End, BindKey::End),
    (KeyCode::PageUp, BindKey::PageUp),
    (KeyCode::PageDown, BindKey::PageDown),
    (KeyCode::CapsLock, BindKey::CapsLock),
    (KeyCode::ArrowUp, BindKey::ArrowUp),
    (KeyCode::ArrowDown, BindKey::ArrowDown),
    (KeyCode::ArrowLeft, BindKey::ArrowLeft),
    (KeyCode::ArrowRight, BindKey::ArrowRight),
    (KeyCode::ShiftLeft, BindKey::ShiftLeft),
    (KeyCode::ShiftRight, BindKey::ShiftRight),
    (KeyCode::ControlLeft, BindKey::ControlLeft),
    (KeyCode::ControlRight, BindKey::ControlRight),
    (KeyCode::AltLeft, BindKey::AltLeft),
    (KeyCode::AltRight, BindKey::AltRight),
    (KeyCode::Minus, BindKey::Minus),
    (KeyCode::Equal, BindKey::Equal),
    (KeyCode::BracketLeft, BindKey::BracketLeft),
    (KeyCode::BracketRight, BindKey::BracketRight),
    (KeyCode::Backslash, BindKey::Backslash),
    (KeyCode::Semicolon, BindKey::Semicolon),
    (KeyCode::Quote, BindKey::Quote),
    (KeyCode::Backquote, BindKey::Backquote),
    (KeyCode::Comma, BindKey::Comma),
    (KeyCode::Period, BindKey::Period),
    (KeyCode::Slash, BindKey::Slash),
    (KeyCode::Numpad0, BindKey::Numpad0),
    (KeyCode::Numpad1, BindKey::Numpad1),
    (KeyCode::Numpad2, BindKey::Numpad2),
    (KeyCode::Numpad3, BindKey::Numpad3),
    (KeyCode::Numpad4, BindKey::Numpad4),
    (KeyCode::Numpad5, BindKey::Numpad5),
    (KeyCode::Numpad6, BindKey::Numpad6),
    (KeyCode::Numpad7, BindKey::Numpad7),
    (KeyCode::Numpad8, BindKey::Numpad8),
    (KeyCode::Numpad9, BindKey::Numpad9),
    (KeyCode::NumpadEnter, BindKey::NumpadEnter),
];

#[must_use]
pub fn bind_key_from_code(code: KeyCode) -> Option<BindKey> {
    KEY_CODE_MAP
        .iter()
        .find_map(|&(key_code, bind)| (key_code == code).then_some(bind))
}

#[must_use]
pub fn code_from_bind_key(key: BindKey) -> Option<KeyCode> {
    KEY_CODE_MAP
        .iter()
        .find_map(|&(key_code, bind)| (bind == key).then_some(key_code))
}

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(
    ScreenEntry,
    EscapeRule = EscapeRule::Refuse,
    MenuLayer,
    WorldPause = WorldPause::Pause
)]
pub struct KeyBindsScreen {
    pub listening: Option<KeyBindAction>,
}

pub(crate) fn bind_widget(action: KeyBindAction) -> WidgetId {
    let index = KeyBindAction::ALL
        .iter()
        .position(|candidate| *candidate == action)
        .unwrap_or(0);
    WidgetId(BIND_ID_BASE.saturating_add(u32::try_from(index).unwrap_or(0)))
}

pub(crate) fn reset_widget(action: KeyBindAction) -> WidgetId {
    let index = KeyBindAction::ALL
        .iter()
        .position(|candidate| *candidate == action)
        .unwrap_or(0);
    WidgetId(RESET_ID_BASE.saturating_add(u32::try_from(index).unwrap_or(0)))
}

fn bind_action(widget: WidgetId) -> Option<KeyBindAction> {
    let index = usize::try_from(widget.0.checked_sub(BIND_ID_BASE)?).ok()?;
    KeyBindAction::ALL.get(index).copied()
}

fn reset_action(widget: WidgetId) -> Option<KeyBindAction> {
    let index = usize::try_from(widget.0.checked_sub(RESET_ID_BASE)?).ok()?;
    KeyBindAction::ALL.get(index).copied()
}

pub(crate) fn key_binds_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    binds: &KeyBinds,
    listening: Option<KeyBindAction>,
) -> Option<Vec<Widget>> {
    let title = language.get("controls.keybinds.title");
    let button = GuiExtent::new(BUTTON_WIDTH, BUTTON_HEIGHT);
    let footer_children = [
        Child::new(button, LayoutCell::default()),
        Child::new(button, LayoutCell::default()),
    ];
    let footer_row = Stack::row(BUTTON_GAP, &footer_children);
    let header = [Child::new(
        text_line_extent(font.str_width(title), None),
        LayoutCell::CENTER,
    )];
    let footer = [Child::new(footer_row.size(), LayoutCell::CENTER)];
    let mut parts = HeaderContentFooter {
        header: &header,
        footer: &footer,
        ..HeaderContentFooter::default()
    }
    .rects(screen);
    let title_rect = parts.next()?;
    let footer_rect = parts.next()?;
    let mut footer_rects = footer_row.rects(footer_rect.x, footer_rect.y);
    let reset_all_rect = footer_rects.next()?;
    let done_rect = footer_rects.next()?;

    let mut list = OptionList::new(screen);
    let mut rows = Vec::new();
    let mut last_category = "";
    let mut category_index: u32 = 0;
    for action in KeyBindAction::ALL {
        let category = action.category_key();
        if category != last_category {
            let label = list.section_label(
                WidgetId(CATEGORY_ID_BASE.saturating_add(category_index)),
                language.get(category),
                font,
            )?;
            rows.push(label);
            last_category = category;
            category_index = category_index.saturating_add(1);
        }
        let caption = bind_caption(
            language,
            action,
            binds.get(action),
            listening == Some(action),
        );
        let [bind_button, reset_button] = list.option_row([
            Widget::new(
                bind_widget(action),
                GuiRect::default(),
                caption,
                WidgetKind::Button,
            ),
            Widget::new(
                reset_widget(action),
                GuiRect::default(),
                language.get("controls.reset").to_owned(),
                WidgetKind::Button,
            ),
        ])?;
        rows.push(bind_button);
        rows.push(reset_button);
    }

    let mut widgets = Vec::with_capacity(rows.len() + 4);
    widgets.push(Widget::new(
        option_sub_screen::TITLE,
        title_rect,
        title.to_owned(),
        WidgetKind::Text {
            max_width: None,
            overflow: Overflow::Cut,
        },
    ));
    widgets.push(list.into_widget());
    widgets.extend(rows);
    widgets.push(Widget::new(
        RESET_ALL,
        reset_all_rect,
        language.get("controls.resetAll").to_owned(),
        WidgetKind::Button,
    ));
    widgets.push(Widget::new(
        option_sub_screen::DONE,
        done_rect,
        language.get("gui.done").to_owned(),
        WidgetKind::Button,
    ));
    Some(widgets)
}

fn key_display(language: &ClientLanguage, key: BindKey) -> &str {
    match key.label() {
        KeyLabel::Literal(text) => text,
        KeyLabel::Translation(key_name) => language.get(key_name),
    }
}

fn bind_caption(
    language: &ClientLanguage,
    action: KeyBindAction,
    key: BindKey,
    listening: bool,
) -> String {
    let key_text = key_display(language, key);
    let value = if listening {
        format!("> {key_text} <")
    } else {
        key_text.to_owned()
    };
    option_caption(
        language,
        "options.generic_value",
        action.translation_key(),
        &value,
    )
}

pub(crate) fn listening_for_key_bind(screens: Query<&KeyBindsScreen, With<TopScreen>>) -> bool {
    screens.iter().any(|screen| screen.listening.is_some())
}

pub(crate) fn capture_key_bind(
    mut keyboard: ResMut<Messages<KeyboardInput>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut screen: Single<&mut KeyBindsScreen, With<TopScreen>>,
    mut options: ResMut<ClientOptions>,
) {
    let Some(action) = screen.listening else {
        return;
    };
    let mut handled = false;
    for event in keyboard.drain() {
        if handled || event.state != ButtonState::Pressed {
            continue;
        }
        keys.clear_just_pressed(event.key_code);
        if event.key_code == KeyCode::Escape {
            screen
                .reborrow()
                .map_unchanged(|state| &mut state.listening)
                .set_if_neq(None);
            handled = true;
            continue;
        }
        if let Some(bind) = bind_key_from_code(event.key_code) {
            let mut next = *options;
            next.key_binds.set(action, bind);
            options.set_if_neq(next);
            screen
                .reborrow()
                .map_unchanged(|state| &mut state.listening)
                .set_if_neq(None);
            handled = true;
        }
    }
}

fn opener_input(stack: &ScreenStack, menus: &Query<&mut Menu>, screen: Entity) -> Option<GuiInput> {
    let below = stack.index_of(screen)?.checked_sub(1)?;
    let opener = stack.iter().nth(below)?;
    menus.get(opener).ok().map(|menu| menu.widgets.input())
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct KeyBindsLayoutSource<'w> {
    size: Res<'w, GuiSize>,
    pointer: Res<'w, GuiPointer>,
    options: Res<'w, ClientOptions>,
    language: Res<'w, ClientLanguage>,
    font: Res<'w, Font>,
    time: Res<'w, Time<Real>>,
}

pub(crate) fn lay_out_key_binds_screen(
    screens: Query<(Entity, Ref<KeyBindsScreen>)>,
    mut menus: Query<&mut Menu>,
    stack: Res<ScreenStack>,
    source: KeyBindsLayoutSource,
    mut commands: Commands,
    mut events: Local<Vec<WidgetEvent>>,
) {
    let extent = GuiExtent::new(source.size.width, source.size.height);
    for (screen, state) in &screens {
        if let Ok(mut menu) = menus.get_mut(screen) {
            let needs_update = menu.widgets.screen() != extent
                || state.is_changed()
                || source.size.is_changed()
                || source.options.is_changed()
                || source.language.is_changed();
            if !needs_update {
                continue;
            }
            if let Some(widgets) = key_binds_screen(
                extent,
                &source.language,
                &source.font,
                &source.options.key_binds,
                state.listening,
            ) && let Some(built) =
                widgets_of(extent, menu.widgets.input(), widgets).map(Menu::new)
            {
                menu.rearrange(built);
            }
            continue;
        }
        let input = opener_input(&stack, &menus, screen)
            .unwrap_or_else(|| GuiInput::new(source.pointer.point()));
        let Some(widgets) = key_binds_screen(
            extent,
            &source.language,
            &source.font,
            &source.options.key_binds,
            state.listening,
        ) else {
            continue;
        };
        let Some(mut built) = widgets_of(extent, input, widgets).map(Menu::new) else {
            continue;
        };
        built
            .widgets
            .focus_initial(None, gui_clock(&source.time), &mut events);
        events.clear();
        commands.entity(screen).try_insert(built);
    }
}

pub(crate) fn follow_key_binds_screen(
    mut events: MessageReader<MenuEvent>,
    mut screens: Query<&mut KeyBindsScreen>,
    mut options: ResMut<ClientOptions>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut commands: Commands,
) {
    let mut next = *options;
    for event in events.read() {
        let Ok(state) = screens.get_mut(event.screen) else {
            continue;
        };
        match event.kind {
            MenuEventKind::Widget(WidgetEvent::Activated {
                widget: option_sub_screen::DONE,
                ..
            }) => {
                commands.entity(event.screen).try_despawn();
            }
            MenuEventKind::Widget(WidgetEvent::Activated {
                widget: RESET_ALL, ..
            }) => {
                next.key_binds = KeyBinds::default();
                state
                    .map_unchanged(|screen| &mut screen.listening)
                    .set_if_neq(None);
            }
            MenuEventKind::Widget(WidgetEvent::Activated { widget, .. }) => {
                if let Some(action) = bind_action(widget) {
                    state
                        .map_unchanged(|screen| &mut screen.listening)
                        .set_if_neq(Some(action));
                } else if let Some(action) = reset_action(widget) {
                    next.key_binds.set(action, action.default_key());
                    state
                        .map_unchanged(|screen| &mut screen.listening)
                        .set_if_neq(None);
                }
            }
            MenuEventKind::CloseRequested => {
                keys.clear_just_pressed(KeyCode::Escape);
                if state.listening.is_some() {
                    state
                        .map_unchanged(|screen| &mut screen.listening)
                        .set_if_neq(None);
                } else {
                    commands.entity(event.screen).try_despawn();
                }
            }
            _ => {}
        }
    }
    options.set_if_neq(next);
}
