use core::array;
use std::collections::VecDeque;

use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{AccumulatedMouseMotion, MouseWheel};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use mcrs_minecraft_client_chat::Chat;
use mcrs_minecraft_client_connection::ClientNetworkSystems;
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_gui_creative::creative_screen_plugin::CreativeContentSystems;
use mcrs_minecraft_gui_creative::loaded_creative_report::LoadedCreativeReport;
use mcrs_minecraft_gui_creative::saved_hotbars::{
    HOTBAR_SLOTS, SavedHotbars, SavedHotbarsPlugin, hotbar_key_name,
};
use mcrs_minecraft_inventory_input::{InventoryClientSet, MenuAction, MenuInput};
use mcrs_minecraft_item::{LAST_HOTBAR_SLOT, Text};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::{CurrentRegistries, Named};
use mcrs_minecraft_resource::rl;

use mcrs_minecraft_client_camera::CursorFocus;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_player::{LocalPlayerTick, MovementInput};
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_client_world::GuiTick;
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

const SAVE_TOOLBAR_ACTIVATOR: KeyCode = KeyCode::KeyC;
const LOAD_TOOLBAR_ACTIVATOR: KeyCode = KeyCode::KeyX;
const TOOLBAR_ACTIVATORS: [KeyCode; 2] = [SAVE_TOOLBAR_ACTIVATOR, LOAD_TOOLBAR_ACTIVATOR];
const LOAD_ACTIVATOR_KEY: &str = "key.loadToolbarActivator";
const HOTBAR_SAVED_KEY: &str = "inventory.hotbarSaved";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HotbarActivator {
    Load,
    Save,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
struct CreativeHotbarRequest {
    viewer: Entity,
    slot: u8,
    activator: HotbarActivator,
}

#[derive(Resource, Default)]
struct PendingHotbarRequests(VecDeque<CreativeHotbarRequest>);

pub struct ClientInputPlugin;

impl Plugin for ClientInputPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<SavedHotbarsPlugin>() {
            app.add_plugins(SavedHotbarsPlugin);
        }
        let read_movement = read_movement_keys.before(LocalPlayerTick);
        #[cfg(feature = "dev")]
        let read_movement = read_movement.before(mcrs_minecraft_client_dev::ScriptedFlightSystems);
        app.init_resource::<AttackInput>()
            .init_resource::<PendingHotbarRequests>()
            .add_message::<SelectSlot>()
            .add_message::<CreativeHotbarRequest>()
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
                    (apply_mouse_look, grab_cursor_on_click).chain(),
                    apply_creative_hotbar
                        .run_if(
                            on_message::<CreativeHotbarRequest>
                                .or_else(pending_hotbar_requests_ready),
                        )
                        .after(ClientNetworkSystems::Receive)
                        .before(InventoryClientSet::Predict)
                        .before(CreativeContentSystems),
                ),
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
    player: Query<(Entity, Option<&Abilities>, Option<&PlayerGameMode>), With<LocalPlayer>>,
    mut requests: MessageWriter<SelectSlot>,
    mut hotbar_requests: MessageWriter<CreativeHotbarRequest>,
) {
    let Some(slot) = (0..=LAST_HOTBAR_SLOT)
        .zip(item_key_codes::HOTBAR)
        .find_map(|(slot, key)| keys.just_pressed(key).then_some(slot))
    else {
        return;
    };
    let Ok((viewer, abilities, game_mode)) = player.single() else {
        return;
    };
    if game_mode.is_some_and(|mode| mode.0 == GameMode::Spectator) {
        return;
    }
    if abilities.is_some_and(|abilities| abilities.instant_build)
        && keys.any_pressed(TOOLBAR_ACTIVATORS)
    {
        let activator = if keys.pressed(LOAD_TOOLBAR_ACTIVATOR) {
            HotbarActivator::Load
        } else {
            HotbarActivator::Save
        };
        hotbar_requests.write(CreativeHotbarRequest {
            viewer,
            slot,
            activator,
        });
        return;
    }
    requests.write(SelectSlot::Slot(slot));
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn pending_hotbar_requests_ready(
    pending: Res<PendingHotbarRequests>,
    saved: Res<SavedHotbars>,
) -> bool {
    !pending.0.is_empty() && saved.is_loaded()
}

#[derive(SystemParam)]
struct HotbarWorld<'w, 's> {
    registries: Option<Res<'w, CurrentRegistries>>,
    items: Option<Res<'w, ItemTable>>,
    report: Option<Res<'w, LoadedCreativeReport>>,
    saved: ResMut<'w, SavedHotbars>,
    pending: ResMut<'w, PendingHotbarRequests>,
    chat: Option<ResMut<'w, Chat>>,
    gui_tick: Option<Res<'w, GuiTick>>,
    holders: Query<
        'w,
        's,
        (
            Option<&'static Abilities>,
            Option<&'static PlayerGameMode>,
            &'static Slots,
        ),
    >,
    stacks: Stacks<'w, 's>,
    menu_inputs: Option<ResMut<'w, Messages<MenuInput>>>,
}

fn apply_creative_hotbar(
    mut requests: MessageReader<CreativeHotbarRequest>,
    mut world: HotbarWorld,
) {
    let (Some(registries), Some(items)) = (world.registries.as_deref(), world.items.as_deref())
    else {
        requests.clear();
        world.pending.0.clear();
        return;
    };
    world.pending.0.extend(requests.read().copied());
    if world.pending.0.is_empty() {
        return;
    }
    world.saved.start_load();
    if !world.saved.is_loaded() {
        return;
    }
    let Some(request) = world.pending.0.pop_front() else {
        return;
    };
    let enabled_features = [rl!("minecraft:vanilla").to_buf()];
    let row = usize::from(request.slot);
    match request.activator {
        HotbarActivator::Load => {
            let writes = world.saved.decode_row(
                row,
                registries,
                items,
                world.report.as_deref(),
                &enabled_features,
            );
            if let Some(menu_inputs) = world.menu_inputs.as_deref_mut() {
                menu_inputs.write(MenuInput {
                    viewer: request.viewer,
                    action: MenuAction::LoadCreativeHotbar(Box::new(writes)),
                });
            }
        }
        HotbarActivator::Save => {
            let Ok((abilities, game_mode, holder_slots)) = world.holders.get(request.viewer) else {
                return;
            };
            let creative_flag = abilities.is_some_and(|abilities| abilities.instant_build);
            let spectator = game_mode.is_some_and(|mode| mode.0 == GameMode::Spectator);
            if !creative_flag || spectator {
                return;
            }
            let current: [Option<ItemStack>; HOTBAR_SLOTS] = array::from_fn(|slot| {
                holder_slots
                    .get(slot)
                    .and_then(|entity| world.stacks.to_value(entity))
            });
            world.saved.save_row(row, &current, registries, items);
            if let (Some(chat), Some(message)) = (world.chat.as_deref_mut(), hotbar_saved_text(row))
            {
                let tick = world.gui_tick.as_deref().map_or(0, |tick| tick.0);
                chat.overlay.set(message, tick);
            }
        }
    }
}

fn hotbar_saved_text(slot: usize) -> Option<Text<Named>> {
    let hotbar_key = hotbar_key_name(slot)?;
    Some(Text::translate(
        HOTBAR_SAVED_KEY,
        [Text::keybind(LOAD_ACTIVATOR_KEY), Text::keybind(hotbar_key)],
    ))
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

pub(crate) fn apply_mouse_look(
    motion: Res<AccumulatedMouseMotion>,
    options: Res<ClientOptions>,
    window: Single<&CursorOptions, With<PrimaryWindow>>,
    transform: Single<&mut PhysicsTransform, With<LocalPlayer>>,
) {
    if window.grab_mode == CursorGrabMode::None || motion.delta == Vec2::ZERO {
        return;
    }
    let turn = motion.delta * degrees_per_motion_unit(options.sensitivity);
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
