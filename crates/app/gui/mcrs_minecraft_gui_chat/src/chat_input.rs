use bevy::clipboard::Clipboard;
use bevy::ecs::system::SystemParam;
use bevy::input::ButtonState;
use bevy::input::InputSystems;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::time::Real;
use bevy::window::{CursorOptions, PrimaryWindow};
use mcrs_minecraft_chat_client::{
    ChatLog, ChatScreen, ClickMode, Context, History, InputStyle, Key, Outcome, RequestIds,
    StyleClick, Tag, UnsentDraft,
};
use mcrs_minecraft_chat_message::{Closed, HistoryChange};
use mcrs_minecraft_client_widget::DOUBLE_CLICK_MS;
use mcrs_minecraft_command::Source;
use mcrs_minecraft_edit_box::{Anchor, Edit};
use mcrs_minecraft_gui_geometry::{GuiPoint, GuiRect};
use mcrs_minecraft_gui_menu::{modifiers, text_width};
use mcrs_minecraft_gui_screen::Backdrop;
use mcrs_minecraft_gui_screen::CHAT_KEY;
use mcrs_minecraft_gui_screen::EscapeRule;
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_gui_screen::despawn_without_entry;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_widget_kernel::KeyModifiers;

use crate::chat_suggestions;
use crate::chat_view::{self, ChatFocus};
use mcrs_minecraft_client_chat::{
    ChatInput, ChatOptions, ClientLookup, CommandHistoryFile, CommandWorld,
};
use mcrs_minecraft_client_world::SendChat;
use mcrs_minecraft_font::{
    ClientLanguage, Font, Span, SpanEvents, Wrap, text_spans_with_events, wrap,
};
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_menu::{CursorGrab, grab};
use mcrs_minecraft_gui_menu::{clipboard_text, copy_text, pastes, screen_key};
use mcrs_minecraft_gui_scene::DEBUG_MODIFIER;
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_scene::gui_clock;

#[derive(Resource, Default)]
pub struct ChatLines {
    pub lines: mcrs_minecraft_chat_client::ChatLines<Vec<Span>>,
    pub events: SpanEvents,
}

pub struct ChatScreenPlugin;

impl Plugin for ChatScreenPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app
            .try_register_required_components::<ChatScreen, ScreenEntry>()
            .and_then(|()| {
                app.try_register_required_components_with::<ChatScreen, EscapeRule>(|| {
                    EscapeRule::Refuse
                })
            })
            .and_then(|()| {
                app.try_register_required_components_with::<ChatScreen, Backdrop>(|| Backdrop::None)
            })
        {
            error!("the chat does not require its screen entry: {error}");
        }
        app.init_resource::<ChatLines>()
            .add_observer(despawn_without_entry::<ChatScreen>)
            .add_observer(leave_draft)
            .add_systems(PreUpdate, chat_keys.after(InputSystems))
            .add_systems(
                Update,
                project_lines
                    .after(mcrs_minecraft_client_chat::ChatLogSystems)
                    .run_if(
                        resource_exists_and_changed::<ChatLog<Text<Named>>>
                            .or_else(resource_exists_and_changed::<ClientLanguage>)
                            .or_else(resource_exists_and_changed::<GuiAtlasLayout>)
                            .or_else(resource_exists_and_changed::<Font>),
                    ),
            );
    }
}

fn project_lines(
    log: Res<ChatLog<Text<Named>>>,
    screens: Query<(), With<ChatScreen>>,
    language: Option<Res<ClientLanguage>>,
    atlas: Option<Res<GuiAtlasLayout>>,
    font: Option<Res<Font>>,
    mut lines: ResMut<ChatLines>,
) {
    let (Some(language), Some(atlas), Some(font)) = (language, atlas, font) else {
        return;
    };
    let changed = language.is_changed() || atlas.is_changed() || font.is_changed();
    if !changed && !log.is_changed() {
        return;
    }
    let open = (!screens.is_empty()).then(|| chat_view::per_page(ChatFocus::Focused));
    project(&log, open, &language, &font, changed, &mut lines);
}

fn project(
    log: &ChatLog<Text<Named>>,
    open: Option<usize>,
    language: &ClientLanguage,
    font: &Font,
    rebuild: bool,
    lines: &mut ChatLines,
) {
    let ChatLines { lines, events } = lines;
    if rebuild {
        events.clear();
    }
    let wrap_message = |text: &Text<Named>, tag: Option<Tag>, rows: &mut Vec<Vec<Span>>| {
        let spans = text_spans_with_events(text, language, WHITE, events);
        wrap(
            &spans,
            chat_view::wrap_width(tag),
            Wrap::ChatLog,
            font,
            rows,
        );
    };
    if rebuild {
        lines.rebuild(log, wrap_message);
    } else {
        lines.sync(log, open, wrap_message);
    }
    events.retain_referenced(lines.lines().flat_map(|line| line.content.iter()));
}

const MODIFIER_KEYS: [KeyCode; 8] = [
    KeyCode::ControlLeft,
    KeyCode::ControlRight,
    KeyCode::SuperLeft,
    KeyCode::SuperRight,
    KeyCode::ShiftLeft,
    KeyCode::ShiftRight,
    KeyCode::AltLeft,
    KeyCode::AltRight,
];

fn capture_keys(keys: &mut ButtonInput<KeyCode>) {
    let held = MODIFIER_KEYS.map(|key| keys.pressed(key));
    let debug_held = keys.pressed(DEBUG_MODIFIER);
    let debug_released = keys.just_released(DEBUG_MODIFIER);
    keys.reset_all();
    for (key, held) in MODIFIER_KEYS.into_iter().zip(held) {
        if held {
            keys.press(key);
        }
    }
    if debug_held || debug_released {
        keys.press(DEBUG_MODIFIER);
    }
    keys.clear();
    if debug_released {
        keys.release(DEBUG_MODIFIER);
    }
}

#[derive(SystemParam)]
struct ChatKeys<'w, 's> {
    keys: ResMut<'w, ButtonInput<KeyCode>>,
    keyboard: MessageReader<'w, 's, KeyboardInput>,
    buttons: Res<'w, ButtonInput<MouseButton>>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    clipboard: Option<ResMut<'w, Clipboard>>,
    size: Res<'w, GuiSize>,
    pointer: Res<'w, GuiPointer>,
    last_cursor: Local<'s, DVec2>,
    input_dragging: Local<'s, bool>,
    last_input_click: Local<'s, Option<u64>>,
}

#[derive(SystemParam)]
struct ChatState<'w, 's> {
    input: ResMut<'w, ChatInput>,
    options: Res<'w, ChatOptions>,
    screens: Query<'w, 's, (Entity, &'static mut ChatScreen)>,
    commands: Commands<'w, 's>,
    history_file: Option<ResMut<'w, CommandHistoryFile>>,
    lines: ResMut<'w, ChatLines>,
    stack: Res<'w, ScreenStack>,
}

fn opening(
    keys: &ButtonInput<KeyCode>,
    stack: &ScreenStack,
    joined: bool,
    input: &mut ChatInput,
) -> Option<(String, InputStyle)> {
    if !stack.is_empty() || !joined {
        return None;
    }
    if keys.just_pressed(CHAT_KEY) {
        return Some(
            input
                .draft
                .take()
                .map_or((String::new(), InputStyle::Plain), |draft| {
                    (draft, InputStyle::Draft)
                }),
        );
    }
    if !keys.just_pressed(KeyCode::Slash) {
        return None;
    }
    Some(match input.draft.take() {
        Some(draft) if draft.starts_with('/') => (draft, InputStyle::Draft),
        other => {
            input.draft = other;
            ("/".to_owned(), InputStyle::Plain)
        }
    })
}

fn chat_keys(
    mut keys: ChatKeys,
    mut state: ChatState,
    world: CommandWorld,
    font: Option<Res<Font>>,
    time: Res<Time<Real>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut sends: MessageWriter<SendChat>,
) {
    let input = &mut *state.input;
    let open = state.screens.single_mut().ok();
    let opened = if open.is_some() {
        None
    } else if let opened @ Some(_) = opening(&keys.keys, &state.stack, world.has_joined(), input) {
        opened
    } else {
        return;
    };
    let now_ms = gui_clock(&time);
    let lookup = world.lookup();
    let source = Source::new(world.level(), &lookup);
    let cx = world.context(&source, *state.options, &input.completions);
    let width = text_width(font.as_deref());
    let rect = chat_view::input_bounds(*keys.size);
    if let Some((initial, style)) = opened {
        let mut screen = ChatScreen::default();
        screen.open(&initial, style, now_ms, &cx, &mut input.request_ids);
        screen.scroll_input(rect, &width);
        state.commands.spawn(screen);
        grab(&mut cursor, CursorGrab::Free);
        keys.keyboard.clear();
        *keys.input_dragging = false;
        *keys.last_input_click = None;
        capture_keys(&mut keys.keys);
        return;
    }
    let Some((entity, mut screen)) = open else {
        return;
    };
    let modifiers = modifiers(&keys.keys);
    let screen = &mut *screen;
    let typed = type_keys(
        &mut keys,
        modifiers,
        screen,
        &mut input.history,
        &cx,
        &mut input.request_ids,
    );
    if typed.scroll {
        screen.scroll_input(rect, &width);
    }
    let moved = *keys.last_cursor != keys.pointer.at();
    *keys.last_cursor = keys.pointer.at();
    if let Some(font) = font.as_deref() {
        input_mouse(
            &mut keys,
            screen,
            moved,
            modifiers.shift,
            font,
            now_ms,
            rect,
        );
        let changed = mouse(
            &keys,
            moved,
            screen,
            &mut state.lines,
            font,
            &cx,
            &mut input.request_ids,
        );
        if changed {
            screen.scroll_input(rect, &width);
        }
    }
    if typed.page != 0 {
        let page = chat_view::per_page(ChatFocus::Focused);
        let lines = page.saturating_sub(1) as isize;
        state.lines.lines.scroll_by(typed.page * lines, page);
    }
    capture_keys(&mut keys.keys);
    if let Some(closed) = screen.closed() {
        close(
            &input.history,
            closed,
            state.history_file.as_deref_mut(),
            &mut sends,
        );
        state.commands.entity(entity).try_despawn();
        grab(&mut cursor, CursorGrab::Grabbed);
    }
}

struct Typed {
    page: isize,
    scroll: bool,
}

fn type_keys(
    keys: &mut ChatKeys,
    modifiers: KeyModifiers,
    screen: &mut ChatScreen,
    history: &mut History,
    cx: &Context<'_, ClientLookup<'_>>,
    request_ids: &mut RequestIds,
) -> Typed {
    let control = modifiers.control;
    let mut typed = Typed {
        page: 0,
        scroll: false,
    };
    for event in keys.keyboard.read() {
        if event.state != ButtonState::Pressed || screen.closed().is_some() {
            continue;
        }
        let key = screen_key(event.key_code, modifiers);
        let outcome = if let Some(key) = key {
            screen.key(key, history, cx, request_ids)
        } else if pastes(event.key_code, modifiers) {
            match clipboard_text(keys.clipboard.as_deref_mut()) {
                Some(text) => screen.type_text(&text, cx, request_ids),
                None => Outcome::Ignored,
            }
        } else if let Some(text) = event.text.as_ref().filter(|_| !control) {
            screen.type_text(text, cx, request_ids)
        } else {
            Outcome::Ignored
        };
        if !matches!(
            outcome,
            Outcome::Ignored | Outcome::Copy(_) | Outcome::Page(_)
        ) {
            typed.scroll = key != Some(Key::Edit(Edit::SelectAll));
        }
        match outcome {
            Outcome::Page(direction) => typed.page += direction,
            Outcome::Copy(text) => copy_text(keys.clipboard.as_deref_mut(), &text),
            _ => {}
        }
    }
    typed
}

fn close(
    history: &History,
    closed: &Closed,
    history_file: Option<&mut CommandHistoryFile>,
    sends: &mut MessageWriter<SendChat>,
) {
    if let Closed::Sent {
        send: Some(sent),
        history: change,
    } = closed
    {
        sends.write(SendChat(sent.clone()));
        if *change == HistoryChange::Changed
            && let Some(file) = history_file
        {
            file.save(history.command_file());
        }
    }
}

fn leave_draft(
    remove: On<Remove<ChatScreen>>,
    screens: Query<&ChatScreen>,
    input: ResMut<ChatInput>,
    options: Res<ChatOptions>,
    mut lines: ResMut<ChatLines>,
) {
    let Ok(screen) = screens.get(remove.event().entity) else {
        return;
    };
    let closed = screen.closed();
    let unsent = if options.save_unsent {
        UnsentDraft::Save
    } else {
        UnsentDraft::Discard
    };
    let draft = mcrs_minecraft_chat_client::keeps_draft(screen.input(), closed, unsent)
        .then(|| screen.input().to_owned());
    input
        .map_unchanged(|input| &mut input.draft)
        .set_if_neq(draft);
    lines.lines.reset_scroll();
}

fn input_mouse(
    keys: &mut ChatKeys,
    screen: &mut ChatScreen,
    moved: bool,
    shift: bool,
    font: &Font,
    now_ms: u64,
    rect: GuiRect,
) {
    let cursor = keys.pointer.point().ivec2();
    let width = |text: &str| font.str_width(text);
    if !keys.buttons.pressed(MouseButton::Left) {
        *keys.input_dragging = false;
    }
    if keys.buttons.just_pressed(MouseButton::Left) {
        if !rect.contains_point(GuiPoint::new(cursor.x, cursor.y)) {
            *keys.input_dragging = false;
            *keys.last_input_click = None;
            return;
        }
        let double = keys
            .last_input_click
            .is_some_and(|previous| now_ms.saturating_sub(previous) <= DOUBLE_CLICK_MS);
        *keys.last_input_click = Some(now_ms);
        *keys.input_dragging = true;
        if double {
            screen.select_input_word(rect, f64::from(cursor.x), &width);
        } else {
            let anchor = if shift { Anchor::Keep } else { Anchor::Move };
            screen.click_input(rect, f64::from(cursor.x), anchor, &width);
        }
    } else if *keys.input_dragging && moved && keys.buttons.pressed(MouseButton::Left) {
        screen.drag_input(rect, f64::from(cursor.x), &width);
    }
}

fn mouse(
    keys: &ChatKeys,
    moved: bool,
    screen: &mut ChatScreen,
    log: &mut ChatLines,
    font: &Font,
    cx: &Context<'_, ClientLookup<'_>>,
    request_ids: &mut RequestIds,
) -> bool {
    let shift = modifiers(&keys.keys).shift;
    let (size, cursor) = (*keys.size, keys.pointer.point().ivec2());
    let left = keys.buttons.just_pressed(MouseButton::Left) && !*keys.input_dragging;
    let rows = chat_suggestions::list_rows(size, font, screen);
    let over = rows.as_ref().and_then(|rows| {
        chat_suggestions::row_under(rows.rect, cursor).map(|row| rows.first + row)
    });
    let hovered = rows
        .and_then(|rows| chat_suggestions::row_at(rows.rect, cursor).map(|row| rows.first + row));
    let step = keys.scroll.delta.y.clamp(-1.0, 1.0);
    if let (Some(_), true) = (over, screen.has_suggestions()) {
        if step as isize != 0 {
            screen.scroll_suggestions(step as isize);
        }
    } else {
        let lines = if shift { step } else { step * 7.0 } as isize;
        if lines != 0 {
            log.lines
                .scroll_by(lines, chat_view::per_page(ChatFocus::Focused));
        }
    }
    if let Some(index) = hovered
        && moved
    {
        screen.hover_suggestion(index);
    }
    if let Some(index) = over
        && left
        && screen.click_suggestion(index, cx, request_ids) == Outcome::Handled
    {
        return true;
    }
    if over.is_some() || !left {
        return false;
    }
    let Some(span) = chat_view::open_chat_span_at(size, &log.lines, cursor, font) else {
        return false;
    };
    let style = StyleClick {
        insertion: span.insertion.as_deref(),
        event: span.click.and_then(|index| log.events.click(index)),
    };
    let mode = if shift {
        ClickMode::Shift
    } else {
        ClickMode::Plain
    };
    !matches!(
        screen.click_style(style, mode, cx, request_ids),
        Outcome::Ignored
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_client_chat::{CommandTree, OnlinePlayers};
    use mcrs_minecraft_client_session::JoinedGame;
    use mcrs_minecraft_edit_box::Step;
    use mcrs_minecraft_gui_fixtures::gui_test_app::{hold, press};
    use mcrs_minecraft_gui_screen::GuiScreenPlugin;
    use mcrs_minecraft_gui_screen::ScreenReplace;
    use mcrs_minecraft_text::{HoverEvent, Style};

    #[test]
    fn trimmed_events_keep_the_scroll_and_stay_bounded() {
        let mut log = ChatLog::default();
        let mut lines = ChatLines::default();
        let language = ClientLanguage::default();
        let font = Font::default();
        let open = Some(chat_view::per_page(ChatFocus::Focused));
        for tick in 0..30 {
            log.push(
                Text::plain(format!("m{tick}")).styled(Style::new().hover(HoverEvent::ShowText {
                    value: "tip".into(),
                })),
                tick,
                None,
            );
        }
        project(&log, open, &language, &font, true, &mut lines);
        lines
            .lines
            .scroll_by(5, chat_view::per_page(ChatFocus::Focused));
        let scroll = lines.lines.scroll();
        assert_eq!(scroll, 5);
        for tick in 30..330 {
            log.push(
                Text::plain(format!("m{tick}")).styled(Style::new().hover(HoverEvent::ShowText {
                    value: "tip".into(),
                })),
                tick,
                None,
            );
            project(&log, open, &language, &font, false, &mut lines);
            assert!(
                lines.events.len() <= 100,
                "events follow the 100 line limit"
            );
        }
        let newest = lines
            .lines
            .lines()
            .next()
            .and_then(|line| line.content.first());
        let hover = newest.and_then(|span| span.hover);
        assert!(hover.and_then(|index| lines.events.hover(index)).is_some());
        assert_eq!(
            lines.lines.scroll(),
            100 - chat_view::per_page(ChatFocus::Focused)
        );
    }

    fn chat_app() -> App {
        let mut app = App::new();
        app.add_plugins((GuiScreenPlugin, ChatScreenPlugin))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseScroll>()
            .init_resource::<GuiSize>()
            .init_resource::<GuiPointer>()
            .init_resource::<Time<Real>>()
            .init_resource::<ChatInput>()
            .init_resource::<ChatLog<Text<Named>>>()
            .init_resource::<ChatOptions>()
            .init_resource::<CommandTree>()
            .init_resource::<OnlinePlayers>()
            .add_message::<KeyboardInput>()
            .add_message::<SendChat>();
        app.world_mut().spawn(JoinedGame {
            player_id: 0,
            dimensions: Vec::new(),
        });
        app.world_mut()
            .spawn((PrimaryWindow, CursorOptions::default()));
        app
    }

    fn open_chat(app: &mut App) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(CHAT_KEY);
        app.update();
    }

    fn chat_screens(app: &mut App) -> Vec<(Entity, EscapeRule)> {
        let world = app.world_mut();
        let mut screens = world.query_filtered::<(Entity, &EscapeRule), With<ChatScreen>>();
        screens
            .iter(world)
            .map(|(entity, rule)| (entity, *rule))
            .collect()
    }

    #[test]
    fn the_chat_key_opens_a_chat_screen_that_closes_on_its_own_escape_or_under_another_screen() {
        let mut app = chat_app();
        open_chat(&mut app);
        let screens = chat_screens(&mut app);
        let [(chat, rule)] = screens.as_slice() else {
            panic!("the chat key opens one chat screen, got {screens:?}");
        };
        assert_eq!(*rule, EscapeRule::Refuse);
        assert_eq!(app.world().resource::<ScreenStack>().top(), Some(*chat));

        type_a(&mut app);
        hold(
            &mut app,
            KeyCode::Escape,
            bevy::input::keyboard::Key::Escape,
        );
        assert!(chat_screens(&mut app).is_empty());
        assert!(app.world().resource::<ScreenStack>().is_empty());
        assert_eq!(app.world().resource::<ChatInput>().draft, None);

        open_chat(&mut app);
        assert_eq!(chat_screens(&mut app).len(), 1);
        type_a(&mut app);
        let covering = app
            .world_mut()
            .spawn(ScreenEntry {
                replace: ScreenReplace::All,
            })
            .id();
        app.update();
        assert!(chat_screens(&mut app).is_empty());
        assert_eq!(app.world().resource::<ScreenStack>().top(), Some(covering));
        assert_eq!(
            app.world().resource::<ChatInput>().draft.as_deref(),
            Some("a")
        );
    }

    fn type_a(app: &mut App) {
        press(
            app,
            KeyCode::KeyA,
            bevy::input::keyboard::Key::Character("a".into()),
            Some("a"),
        );
    }

    #[test]
    fn a_change_of_the_draft_does_not_reproject_the_lines() {
        use mcrs_minecraft_gui_fixtures::gui_test_assets::{ATLAS, corpus_font};

        let mut app = chat_app();
        app.insert_resource(ClientLanguage::default())
            .insert_resource(ATLAS.layout.clone())
            .insert_resource(corpus_font().clone());
        let projected = |app: &mut App| {
            app.update();
            app.world().resource_ref::<ChatLines>().last_changed()
        };
        let first = projected(&mut app);
        assert_eq!(projected(&mut app), first);
        app.world_mut().resource_mut::<ChatInput>().draft = Some("a".to_owned());
        assert_eq!(projected(&mut app), first);
        app.world_mut()
            .resource_mut::<ChatLog<Text<Named>>>()
            .push(Text::plain("hi"), 0, None);
        assert_ne!(projected(&mut app), first);
    }

    #[test]
    fn held_modifiers_survive_chat_capture_across_frames() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::ControlLeft);
        capture_keys(&mut keys);

        keys.press(KeyCode::KeyA);
        let held = modifiers(&keys);
        assert_eq!(
            screen_key(KeyCode::KeyA, held),
            Some(Key::Edit(Edit::SelectAll))
        );
        assert_eq!(
            screen_key(KeyCode::Backspace, held),
            Some(Key::Edit(Edit::Backspace(Step::Word)))
        );
        capture_keys(&mut keys);
        assert!(!keys.pressed(KeyCode::KeyA), "chat captures the typed key");
        assert!(
            keys.pressed(KeyCode::ControlLeft),
            "the held modifier remains down"
        );
        assert!(
            !keys.just_pressed(KeyCode::ControlLeft),
            "capture does not synthesize a press"
        );

        keys.release(KeyCode::ControlLeft);
        keys.press(KeyCode::ShiftLeft);
        capture_keys(&mut keys);
        assert_eq!(
            screen_key(KeyCode::ArrowLeft, modifiers(&keys)),
            Some(Key::Edit(Edit::Left {
                step: Step::Char,
                anchor: Anchor::Keep
            }))
        );
        keys.release(KeyCode::ShiftLeft);
        capture_keys(&mut keys);
        assert!(
            !keys.pressed(KeyCode::ShiftLeft),
            "released modifiers do not remain stuck"
        );
    }
}
