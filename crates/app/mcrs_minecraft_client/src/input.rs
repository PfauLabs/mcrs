use bevy::ecs::system::SystemParam;
use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow, WindowEvent};
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_item::LAST_HOTBAR_SLOT;

use mcrs_minecraft_client_camera::CursorFocus;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_player::{LocalPlayerTick, MovementInput};
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_client_world::attack_input::AttackInput;
use mcrs_minecraft_client_world::hotbar_sync::SelectSlot;
use mcrs_minecraft_client_world::wheel_input::{WheelInput, WheelInputSet, WheelNotches};
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds};
use mcrs_minecraft_gui_container::click_state::notches_per_unit;
use mcrs_minecraft_gui_container::item_key_codes;
use mcrs_minecraft_gui_in_world::PausePlugin;
use mcrs_minecraft_gui_scene::{DEBUG_MODIFIER, DebugChordKeys};
use mcrs_minecraft_gui_screen::ScreenStack;

const FLY_SPEED_PER_NOTCH: f32 = 0.005;
const FLY_SPEED_MIN: f32 = 0.0;
const FLY_SPEED_MAX: f32 = 0.2;

const DEGREES_PER_MOTION_UNIT: f32 = 0.15;

const TOOLBAR_ACTIVATORS: [KeyCode; 2] = [KeyCode::KeyC, KeyCode::KeyX];

pub struct ClientInputPlugin;

impl Plugin for ClientInputPlugin {
    fn build(&self, app: &mut App) {
        let read_movement = read_movement_keys.before(LocalPlayerTick);
        #[cfg(feature = "dev")]
        let read_movement = read_movement.before(mcrs_minecraft_client_dev::ScriptedFlightSystems);
        app.init_resource::<AttackInput>()
            .add_message::<SelectSlot>()
            .add_message::<WindowEvent>()
            .add_systems(PreUpdate, track_cursor_focus)
            .add_systems(FixedUpdate, read_movement)
            .add_systems(
                RunFixedMainLoop,
                (
                    read_attack_input,
                    read_hotbar_keys
                        .run_if(cursor_grabbed_without_screen)
                        .before(WheelInputSet::Apply),
                )
                    .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            )
            .add_systems(
                RunFixedMainLoop,
                (
                    read_wheel
                        .in_set(WheelInputSet::Read)
                        .run_if(on_message::<MouseWheel>),
                    apply_wheel
                        .in_set(WheelInputSet::Apply)
                        .run_if(wheel_has_notches),
                ),
            )
            .add_systems(
                Update,
                (
                    apply_mouse_look.run_if(on_message::<WindowEvent>.or_else(
                        any_match_filter::<(With<PrimaryWindow>, Changed<CursorOptions>)>,
                    )),
                    grab_cursor_on_click,
                )
                    .chain(),
            );
        #[cfg(not(target_family = "wasm"))]
        app.add_systems(
            Update,
            toggle_fullscreen.run_if(bevy::input::common_conditions::input_just_pressed(
                KeyCode::F11,
            )),
        );
    }

    fn finish(&self, app: &mut App) {
        if !app.is_plugin_added::<PausePlugin>() {
            app.add_systems(Update, release_cursor_on_escape.before(apply_mouse_look));
        }
    }
}

fn read_movement_keys(
    keys: Res<ButtonInput<KeyCode>>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    chord_keys: Option<Res<DebugChordKeys>>,
    mut input: ResMut<MovementInput>,
) {
    input.set_if_neq(pressed(&keys, &cursor, chord_keys.as_deref()));
}

fn pressed(
    keys: &ButtonInput<KeyCode>,
    cursor: &CursorOptions,
    chord_keys: Option<&DebugChordKeys>,
) -> MovementInput {
    if cursor.grab_mode == CursorGrabMode::None {
        return MovementInput::EMPTY;
    }
    let active =
        |key| keys.pressed(key) && !chord_keys.is_some_and(|chords| chords.is_suppressed(key));
    MovementInput {
        forward: active(KeyCode::KeyW),
        backward: active(KeyCode::KeyS),
        left: active(KeyCode::KeyA),
        right: active(KeyCode::KeyD),
        jump: active(KeyCode::Space),
        shift: active(KeyCode::ShiftLeft),
        sprint: active(KeyCode::ControlLeft),
    }
}

fn read_attack_input(
    buttons: Res<ButtonInput<MouseButton>>,
    screens: OpenScreens,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    mut input: ResMut<AttackInput>,
) {
    let screen_open = cursor.grab_mode == CursorGrabMode::None || !screens.none();
    let presses = if !screen_open && buttons.just_pressed(MouseButton::Left) {
        input.presses.saturating_add(1)
    } else {
        input.presses
    };
    input.set_if_neq(AttackInput {
        presses,
        down: !screen_open && buttons.pressed(MouseButton::Left),
        screen_open,
        screen_opened: screen_open || input.screen_opened,
    });
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct WheelSums {
    horizontal: f64,
    vertical: f64,
}

impl WheelSums {
    fn add(&mut self, horizontal: f64, vertical: f64) -> WheelNotches {
        WheelNotches {
            horizontal: take_notches(&mut self.horizontal, horizontal),
            vertical: take_notches(&mut self.vertical, vertical),
        }
    }
}

fn take_notches(sum: &mut f64, value: f64) -> i32 {
    if value.partial_cmp(&0.0) != (*sum).partial_cmp(&0.0) {
        *sum = 0.0;
    }
    *sum += value;
    let notches = sum.trunc();
    *sum -= notches;
    notches as i32
}

fn fly_speed_after(speed: f32, vertical_notches: i32) -> f32 {
    (speed + vertical_notches as f32 * FLY_SPEED_PER_NOTCH).clamp(FLY_SPEED_MIN, FLY_SPEED_MAX)
}

fn wheel_has_notches(input: Res<WheelInput>) -> bool {
    !input.notches().is_empty()
}

fn read_wheel(
    mut wheel: MessageReader<MouseWheel>,
    mut sums: Local<WheelSums>,
    screens: OpenScreens,
    window: Option<Single<(&Window, &CursorOptions), With<PrimaryWindow>>>,
    players: Query<(), With<LocalPlayer>>,
    mut input: ResMut<WheelInput>,
) {
    let scale_factor = window.and_then(|window| {
        let (window, cursor) = window.into_inner();
        (cursor.grab_mode != CursorGrabMode::None).then(|| window.scale_factor())
    });
    let Some(scale_factor) = scale_factor.filter(|_| screens.none() && !players.is_empty()) else {
        wheel.clear();
        return;
    };
    input.extend(
        wheel
            .read()
            .map(|event| {
                let per_unit = notches_per_unit(event.unit, scale_factor);
                sums.add(f64::from(event.x) * per_unit, f64::from(event.y) * per_unit)
            })
            .filter(|notches| *notches != WheelNotches::ZERO),
    );
}

fn apply_wheel(
    mut input: ResMut<WheelInput>,
    mut player: Query<(&mut AbilitySpeeds, Option<&PlayerGameMode>), With<LocalPlayer>>,
    mut requests: MessageWriter<SelectSlot>,
) {
    let notches = input.claim();
    let Ok((speeds, game_mode)) = player.single_mut() else {
        return;
    };
    if game_mode.is_some_and(|mode| mode.0 == GameMode::Spectator) {
        let speed = notches.fold(speeds.flying, |speed, notches| {
            fly_speed_after(speed, notches.vertical)
        });
        speeds
            .map_unchanged(|speeds| &mut speeds.flying)
            .set_if_neq(speed);
    } else {
        requests.write_batch(notches.map(|notches| SelectSlot::Scroll(notches.dominant())));
    }
}

fn read_hotbar_keys(
    keys: Res<ButtonInput<KeyCode>>,
    player: Query<(Option<&Abilities>, Option<&PlayerGameMode>), With<LocalPlayer>>,
    mut requests: MessageWriter<SelectSlot>,
) {
    let Some(slot) = (0..=LAST_HOTBAR_SLOT)
        .zip(item_key_codes::HOTBAR)
        .find_map(|(slot, key)| keys.just_pressed(key).then_some(slot))
    else {
        return;
    };
    let Ok((abilities, game_mode)) = player.single() else {
        return;
    };
    if game_mode.is_some_and(|mode| mode.0 == GameMode::Spectator) {
        return;
    }
    if abilities.is_some_and(|abilities| abilities.instant_build)
        && keys.any_pressed(TOOLBAR_ACTIVATORS)
    {
        return;
    }
    requests.write(SelectSlot::Slot(slot));
}

fn grab_cursor_on_click(
    buttons: Res<ButtonInput<MouseButton>>,
    screens: OpenScreens,
    players: Query<(), With<LocalPlayer>>,
    mut window: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if buttons.just_pressed(MouseButton::Left) && !players.is_empty() && screens.none() {
        window.grab_mode = CursorGrabMode::Locked;
        window.visible = false;
    }
}

fn release_cursor_on_escape(
    keys: Res<ButtonInput<KeyCode>>,
    screens: OpenScreens,
    mut window: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if keys.just_pressed(KeyCode::Escape) && screens.none() {
        window.grab_mode = CursorGrabMode::None;
        window.visible = true;
    }
}

#[derive(SystemParam)]
pub(crate) struct OpenScreens<'w> {
    stack: Option<Res<'w, ScreenStack>>,
}

impl OpenScreens<'_> {
    fn none(&self) -> bool {
        self.stack.as_deref().is_none_or(ScreenStack::is_empty)
    }
}

pub(crate) fn cursor_grabbed_without_screen(
    screens: OpenScreens,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
) -> bool {
    cursor.grab_mode != CursorGrabMode::None && screens.none()
}

fn track_cursor_focus(
    screens: OpenScreens,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    mut focus: ResMut<CursorFocus>,
) {
    focus.set_if_neq(if cursor_grabbed_without_screen(screens, cursor) {
        CursorFocus::World
    } else {
        CursorFocus::Interface
    });
}

#[cfg(not(target_family = "wasm"))]
fn toggle_fullscreen(keys: Res<ButtonInput<KeyCode>>, mut options: ResMut<ClientOptions>) {
    if keys.just_pressed(KeyCode::F11) && !keys.pressed(DEBUG_MODIFIER) {
        options.fullscreen = !options.fullscreen;
    }
}

fn degrees_per_motion_unit(sensitivity: f32) -> f32 {
    let factor = 0.6 * sensitivity + 0.2;
    DEGREES_PER_MOTION_UNIT * 8.0 * factor.powi(3)
}

struct MotionGate {
    window: Entity,
    focused: bool,
    captured: bool,
}

fn apply_mouse_look(
    mut events: MessageReader<WindowEvent>,
    mut last_gate: Local<Option<MotionGate>>,
    options: Res<ClientOptions>,
    window: Option<Single<(Entity, &Window, &CursorOptions), With<PrimaryWindow>>>,
    transform: Option<Single<&mut PhysicsTransform, With<LocalPlayer>>>,
) {
    let Some(window) = window else {
        events.clear();
        *last_gate = None;
        return;
    };
    let (entity, window, cursor) = *window;
    let captured = cursor.grab_mode != CursorGrabMode::None;
    let mut gate = last_gate
        .take()
        .filter(|gate| gate.window == entity)
        .unwrap_or(MotionGate {
            window: entity,
            focused: window.focused,
            captured,
        });
    let mut motion = Vec2::ZERO;
    for event in events.read() {
        match event {
            WindowEvent::MouseMotion(event) if gate.focused => motion += event.delta,
            WindowEvent::WindowFocused(event) if event.window == entity => {
                gate.focused = event.focused;
            }
            _ => {}
        }
    }
    let stayed_captured = gate.captured && captured;
    *last_gate = Some(MotionGate { captured, ..gate });
    let Some(transform) = transform else {
        return;
    };
    if !stayed_captured || motion == Vec2::ZERO {
        return;
    }
    let turn = motion * degrees_per_motion_unit(options.sensitivity);
    let rotation = transform.rotation.turn(turn.x, turn.y);
    transform
        .into_inner()
        .map_unchanged(|transform| &mut transform.rotation)
        .set_if_neq(rotation);
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_gui_screen::{GuiScreenPlugin, ScreenEntry};

    use super::*;

    #[test]
    fn each_notch_steps_the_fly_speed_within_its_limits() {
        for (notch, notches, expected) in [
            (1, 30, 0.199_999_96_f32),
            (1, 31, 0.2_f32),
            (-1, 10, 7.450_581e-9_f32),
            (-1, 11, 0.0_f32),
        ] {
            let speed = (0..notches).fold(0.05_f32, |speed, _| fly_speed_after(speed, notch));
            assert_eq!(speed.to_bits(), expected.to_bits(), "{notches} x {notch}");
        }
    }

    #[test]
    fn a_wheel_sum_gives_whole_notches_and_resets_on_a_sign_change() {
        let cases: [(&str, &[f64], i32, f64); 4] = [
            ("two halves give one notch", &[0.5, 0.5], 1, 0.0),
            ("a sign change resets the sum", &[0.7, -0.2], 0, -0.2),
            ("a fraction below one notch", &[0.3], 0, 0.3),
            ("truncation toward zero", &[-1.5], -1, -0.5),
        ];
        for (name, values, notches, rest) in cases {
            let mut sums = WheelSums::default();
            let total: i32 = values
                .iter()
                .map(|&value| sums.add(0.0, value).vertical)
                .sum();
            assert_eq!((total, sums.vertical), (notches, rest), "{name}");
        }
        let mut sums = WheelSums::default();
        let _notches = sums.add(0.4, 0.0);
        let _notches = sums.add(0.0, 0.0);
        assert_eq!(
            sums.horizontal, 0.0,
            "a horizontal value of 0 resets its sum"
        );
    }

    #[test]
    fn the_cursor_focus_is_on_the_world_while_the_cursor_is_grabbed_without_a_screen() {
        let mut app = App::new();
        app.add_plugins((bevy::input::InputPlugin, GuiScreenPlugin))
            .init_resource::<CursorFocus>()
            .add_systems(Update, track_cursor_focus);
        let window = app
            .world_mut()
            .spawn((
                PrimaryWindow,
                CursorOptions {
                    grab_mode: CursorGrabMode::Locked,
                    ..default()
                },
            ))
            .id();
        let focus = |app: &App| *app.world().resource::<CursorFocus>();
        app.update();
        assert_eq!(focus(&app), CursorFocus::World);
        let screen = app.world_mut().spawn(ScreenEntry::default()).id();
        app.update();
        assert_eq!(focus(&app), CursorFocus::Interface, "a screen is open");
        app.world_mut().despawn(screen);
        app.update();
        assert_eq!(focus(&app), CursorFocus::World);
        app.world_mut()
            .get_mut::<CursorOptions>(window)
            .unwrap()
            .grab_mode = CursorGrabMode::None;
        app.update();
        assert_eq!(focus(&app), CursorFocus::Interface, "the cursor is free");
    }

    #[test]
    fn the_sensitivity_sets_the_degrees_of_each_unit_of_motion() {
        for (sensitivity, degrees) in [(0.0, 0.0096), (0.5, 0.15), (1.0, 0.6144)] {
            let turned = degrees_per_motion_unit(sensitivity);
            assert!(
                (turned - degrees).abs() <= degrees * 1e-6,
                "sensitivity {sensitivity}: {turned} degrees"
            );
        }
    }
}
