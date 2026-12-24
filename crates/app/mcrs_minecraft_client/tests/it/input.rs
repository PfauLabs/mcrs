use bevy::input::mouse::{AccumulatedMouseMotion, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use mcrs_minecraft_client::input::ClientInputPlugin;
use mcrs_minecraft_client_camera::CursorFocus;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_player::MovementInput;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_client_world::client_world_plugin::ClientWorldPlugin;
use mcrs_minecraft_client_world::hotbar_sync::HotbarSyncPlugin;
use mcrs_minecraft_client_world::wheel_input::{WheelInput, WheelInputSet, WheelNotches};
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds, GameMode, PlayerGameMode};
use mcrs_minecraft_gui_screen::{GuiScreenPlugin, ScreenEntry};
use mcrs_schedule_fixtures::ambiguous_schedule;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ClaimBy {
    #[default]
    Nobody,
    Interface,
    World,
}

#[derive(Resource, Default)]
struct Interceptors {
    claim_by: ClaimBy,
    seen_by_world: Vec<WheelNotches>,
    seen_after_apply: Vec<WheelNotches>,
}

fn intercept_interface(interceptors: Res<Interceptors>, mut wheel: ResMut<WheelInput>) {
    if interceptors.claim_by == ClaimBy::Interface {
        wheel.claim();
    }
}

fn intercept_world(mut interceptors: ResMut<Interceptors>, mut wheel: ResMut<WheelInput>) {
    interceptors.seen_by_world = wheel.notches().to_vec();
    if interceptors.claim_by == ClaimBy::World {
        wheel.claim();
    }
}

fn read_after_apply(mut interceptors: ResMut<Interceptors>, wheel: Res<WheelInput>) {
    interceptors.seen_after_apply = wheel.notches().to_vec();
}

const START_SLOT: u8 = 4;

struct WheelSession {
    app: App,
    window: Entity,
    player: Entity,
}

impl WheelSession {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins((
            bevy::time::TimePlugin,
            bevy::input::InputPlugin,
            GuiScreenPlugin,
            ClientWorldPlugin,
            HotbarSyncPlugin,
            ClientInputPlugin,
        ))
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<ClientOptions>()
        .init_resource::<CursorFocus>()
        .init_resource::<MovementInput>()
        .init_resource::<Interceptors>()
        .add_systems(
            RunFixedMainLoop,
            (
                intercept_interface.in_set(WheelInputSet::InterceptInterface),
                intercept_world.in_set(WheelInputSet::InterceptWorld),
            ),
        )
        .add_systems(Update, read_after_apply);
        app.finish();
        app.cleanup();
        let window = app
            .world_mut()
            .spawn((
                PrimaryWindow,
                Window::default(),
                CursorOptions {
                    grab_mode: CursorGrabMode::Locked,
                    ..default()
                },
            ))
            .id();
        let player = app
            .world_mut()
            .spawn((
                LocalPlayer,
                Abilities::new(GameMode::Survival),
                AbilitySpeeds::default(),
                Selected(START_SLOT),
            ))
            .id();
        Self {
            app,
            window,
            player,
        }
    }

    fn scroll(&mut self, y: f32, claim_by: ClaimBy) -> Selected {
        self.app.world_mut().resource_mut::<Interceptors>().claim_by = claim_by;
        self.app.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y,
            window: Entity::PLACEHOLDER,
            phase: TouchPhase::Moved,
        });
        self.app.update();
        assert_eq!(
            self.app.world().resource::<Interceptors>().seen_after_apply,
            [],
            "after the last set"
        );
        *self.app.world().get::<Selected>(self.player).unwrap()
    }

    fn seen_by_world(&self) -> &[WheelNotches] {
        &self.app.world().resource::<Interceptors>().seen_by_world
    }

    fn set_grab_mode(&mut self, grab_mode: CursorGrabMode) {
        self.app
            .world_mut()
            .get_mut::<CursorOptions>(self.window)
            .unwrap()
            .grab_mode = grab_mode;
    }

    fn flying_speed(&self) -> f32 {
        self.app
            .world()
            .get::<AbilitySpeeds>(self.player)
            .unwrap()
            .flying
    }
}

const ONE_NOTCH: WheelNotches = WheelNotches {
    horizontal: 0,
    vertical: 1,
};

#[test]
fn the_client_input_has_a_defined_order_up_to_the_selected_slot() {
    let mut session = WheelSession::new();
    assert_eq!(
        ambiguous_schedule("client input", session.app.world_mut(), RunFixedMainLoop),
        None
    );
}

#[test]
fn a_wheel_event_under_an_interface_has_no_result_and_keeps_the_partial_notch() {
    let mut session = WheelSession::new();
    let start = Selected(START_SLOT);
    assert_eq!(session.scroll(0.6, ClaimBy::Nobody), start);

    let screen = session.app.world_mut().spawn(ScreenEntry::default()).id();
    assert_eq!(
        session.scroll(1.0, ClaimBy::Nobody),
        start,
        "a screen is open"
    );
    assert_eq!(session.seen_by_world(), []);
    session.app.world_mut().despawn(screen);

    session.set_grab_mode(CursorGrabMode::None);
    assert_eq!(
        session.scroll(1.0, ClaimBy::Nobody),
        start,
        "the cursor is free"
    );
    assert_eq!(session.seen_by_world(), []);
    session.set_grab_mode(CursorGrabMode::Locked);

    assert_eq!(
        session.scroll(0.4, ClaimBy::Nobody),
        Selected(START_SLOT - 1)
    );
    assert_eq!(session.seen_by_world(), [ONE_NOTCH]);
}

#[test]
fn a_claim_takes_the_notches_of_its_own_frame_only() {
    let mut session = WheelSession::new();
    for (claim_by, seen_by_world, claimed, next) in [
        (ClaimBy::Interface, &[][..], START_SLOT, START_SLOT - 1),
        (ClaimBy::World, &[ONE_NOTCH], START_SLOT - 1, START_SLOT - 2),
    ] {
        assert_eq!(
            session.scroll(1.0, claim_by),
            Selected(claimed),
            "{claim_by:?}"
        );
        assert_eq!(session.seen_by_world(), seen_by_world, "{claim_by:?}");
        assert_eq!(
            session.scroll(1.0, ClaimBy::Nobody),
            Selected(next),
            "the frame after {claim_by:?}"
        );
    }

    session.app.world_mut().despawn(session.window);
    session.scroll(1.0, ClaimBy::Nobody);
    assert_eq!(session.seen_by_world(), [], "no window");
}

#[test]
fn a_claim_keeps_the_flying_speed_of_a_spectator() {
    let mut session = WheelSession::new();
    session
        .app
        .world_mut()
        .entity_mut(session.player)
        .insert(PlayerGameMode(GameMode::Spectator));
    let start = Selected(START_SLOT);
    let initial = session.flying_speed();
    assert_eq!(session.scroll(2.0, ClaimBy::World), start);
    assert_eq!(session.flying_speed(), initial);
    assert_eq!(session.scroll(1.0, ClaimBy::Nobody), start);
    assert_eq!(session.flying_speed(), initial + 0.005);
}

mod saved_hotbar_activators {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use bevy::app::TaskPoolPlugin;
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::input::{ButtonState, InputPlugin};
    use bevy::prelude::*;
    use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
    use mcrs_minecraft_client::input::ClientInputPlugin;
    use mcrs_minecraft_client_camera::CursorFocus;
    use mcrs_minecraft_client_chat::{Chat, ClientChatPlugin};
    use mcrs_minecraft_client_options::ClientOptions;
    use mcrs_minecraft_client_player::MovementInput;
    use mcrs_minecraft_client_session::LocalPlayer;
    use mcrs_minecraft_client_world::GuiTick;
    use mcrs_minecraft_client_world::client_world_plugin::ClientWorldPlugin;
    use mcrs_minecraft_client_world::hotbar_sync::{
        ApplySelectedSlot, HotbarSyncPlugin, SelectSlot,
    };
    use mcrs_minecraft_client_world::wheel_input::WheelInputSet;
    use mcrs_minecraft_engine_item::{ItemCommandsExt, ItemPlugin, StackCommandsExt};
    use mcrs_minecraft_engine_slots::{Selected, Slots};
    use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds, GameMode, PlayerGameMode};
    use mcrs_minecraft_gui_creative::saved_hotbars::{HOTBAR_SLOTS, SavedHotbars};
    use mcrs_minecraft_gui_fixtures::gui_test_assets::{TABLE, corpus_language};
    use mcrs_minecraft_gui_screen::GuiScreenPlugin;
    use mcrs_minecraft_inventory_input::{HotbarSlotWrite, MenuAction, MenuInput};
    use mcrs_minecraft_item_shape::{NameLookup, NameTable};
    use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
    use mcrs_minecraft_item_table::ItemTable;
    use mcrs_minecraft_registries::CurrentRegistries;
    use mcrs_minecraft_registry_fixtures::test_registries;
    use mcrs_minecraft_resource::ResourceLocation;

    const START_SLOT: u8 = 4;
    const EMPTY_LOADS: &[[HotbarSlotWrite; HOTBAR_SLOTS]] = &[];

    #[derive(Resource, Default)]
    struct RecordedLoads(Vec<[HotbarSlotWrite; HOTBAR_SLOTS]>);

    #[derive(Resource, Default)]
    struct RecordedSelects(Vec<SelectSlot>);

    fn record_loads(mut inputs: MessageReader<MenuInput>, mut loads: ResMut<RecordedLoads>) {
        for input in inputs.read() {
            if let MenuAction::LoadCreativeHotbar(slots) = &input.action {
                loads.0.push((**slots).clone());
            }
        }
    }

    fn record_selects(mut selects: MessageReader<SelectSlot>, mut out: ResMut<RecordedSelects>) {
        out.0.extend(selects.read().copied());
    }

    fn temp_hotbar_path(tag: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!(
                "mcrs-client-hotbar-{tag}-{}-{id}",
                std::process::id()
            ))
            .join("hotbar.nbt")
    }

    fn stack(item: &str, count: u8) -> ItemStack {
        let id = TABLE
            .id(NameTable::Item, ResourceLocation::read(item).unwrap())
            .unwrap();
        ItemStack::new(Kind(id), Count::new(count).unwrap())
    }

    struct ActivatorSession {
        app: App,
        window: Entity,
        player: Entity,
        path: PathBuf,
    }

    impl ActivatorSession {
        fn new(tag: &str, mode: GameMode) -> Self {
            let path = temp_hotbar_path(tag);
            let mut app = App::new();
            app.add_plugins((
                TaskPoolPlugin::default(),
                bevy::time::TimePlugin,
                InputPlugin,
                GuiScreenPlugin,
                ClientWorldPlugin,
                HotbarSyncPlugin,
                ItemPlugin,
                ClientChatPlugin {
                    command_history: None,
                },
                ClientInputPlugin,
            ))
            .insert_resource(SavedHotbars::with_path(path.clone()))
            .insert_resource(CurrentRegistries::new(test_registries().clone()))
            .insert_resource::<ItemTable>(*TABLE)
            .insert_resource(GuiTick(1))
            .init_resource::<bevy::input::mouse::AccumulatedMouseMotion>()
            .init_resource::<ClientOptions>()
            .init_resource::<CursorFocus>()
            .init_resource::<MovementInput>()
            .init_resource::<RecordedLoads>()
            .init_resource::<RecordedSelects>()
            .add_message::<MenuInput>()
            .add_systems(
                RunFixedMainLoop,
                record_selects
                    .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop)
                    .after(WheelInputSet::Apply)
                    .before(ApplySelectedSlot),
            )
            .add_systems(PostUpdate, record_loads);
            app.finish();
            app.cleanup();
            let window = app
                .world_mut()
                .spawn((
                    PrimaryWindow,
                    Window::default(),
                    CursorOptions {
                        grab_mode: CursorGrabMode::Locked,
                        ..default()
                    },
                ))
                .id();
            let player = app
                .world_mut()
                .spawn((
                    LocalPlayer,
                    Abilities::new(mode),
                    AbilitySpeeds::default(),
                    PlayerGameMode(mode),
                    Selected(START_SLOT),
                    Slots::new(HOTBAR_SLOTS),
                ))
                .id();
            Self {
                app,
                window,
                player,
                path,
            }
        }

        fn set_hotbar_slot(&mut self, index: u16, item: Option<ItemStack>) {
            let player = self.player;
            let occupant = self
                .app
                .world()
                .get::<Slots>(player)
                .and_then(|slots| slots.get(usize::from(index)));
            let mut commands = self.app.world_mut().commands();
            if let Some(occupant) = occupant {
                commands.entity(occupant).despawn();
            }
            if let Some(item) = item {
                commands.spawn_stack(item).put_at(player, index);
            }
            self.app.world_mut().flush();
        }

        fn set_mode(&mut self, mode: GameMode) {
            self.app
                .world_mut()
                .entity_mut(self.player)
                .insert((Abilities::new(mode), PlayerGameMode(mode)));
        }

        fn press_chord(&mut self, held: &[KeyCode], tapped: KeyCode) {
            let window = self.window;
            let event = |key_code| KeyboardInput {
                key_code,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window,
            };
            {
                let mut messages = self
                    .app
                    .world_mut()
                    .resource_mut::<Messages<KeyboardInput>>();
                for &key in held {
                    messages.write(event(key));
                }
                messages.write(event(tapped));
            }
            self.app.update();
            self.app
                .world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
        }

        fn wait_loaded(&mut self) {
            for _ in 0..100_000 {
                if self.app.world().resource::<SavedHotbars>().is_loaded() {
                    return;
                }
                self.app.update();
                std::thread::yield_now();
            }
            panic!("saved hotbars did not finish loading");
        }

        fn wait_file_written(&mut self) {
            for _ in 0..100_000 {
                self.app.update();
                if self.path.exists() {
                    return;
                }
                std::thread::yield_now();
            }
            panic!("hotbar.nbt was not written");
        }

        fn overlay_text(&self) -> Option<String> {
            let language = corpus_language();
            self.app
                .world()
                .resource::<Chat>()
                .overlay
                .shown(1, 0.0)
                .map(|(text, _)| language.plain_text(text))
        }

        fn clear_overlay(&mut self) {
            *self.app.world_mut().resource_mut::<Chat>() = Chat::default();
        }

        fn take_loads(&mut self) -> Vec<[HotbarSlotWrite; HOTBAR_SLOTS]> {
            std::mem::take(&mut self.app.world_mut().resource_mut::<RecordedLoads>().0)
        }

        fn take_selects(&mut self) -> Vec<SelectSlot> {
            std::mem::take(&mut self.app.world_mut().resource_mut::<RecordedSelects>().0)
        }

        fn selected(&self) -> Selected {
            *self.app.world().get::<Selected>(self.player).unwrap()
        }

        fn cleanup_dir(&self) {
            if let Some(dir) = self.path.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    #[cfg(not(target_family = "wasm"))]
    fn all_empty_hotbar_nbt() -> Vec<u8> {
        let mut bytes = vec![0x0A, 0x00, 0x00, 0x03, 0x00, 0x0B];
        bytes.extend_from_slice(b"DataVersion");
        bytes.extend_from_slice(&mcrs_minecraft_core::VERSION.world_version.to_be_bytes());
        for key in b'0'..=b'8' {
            bytes.extend_from_slice(&[0x09, 0x00, 0x01, key, 0x0A, 0x00, 0x00, 0x00, 0x09]);
            bytes.extend_from_slice(&[0x00; 9]);
        }
        bytes.push(0x00);
        bytes
    }

    #[test]
    fn creative_activators_save_load_prefer_load_and_preserve_selected_slot() {
        let mut session = ActivatorSession::new("save-load", GameMode::Creative);
        let stone37 = stack("minecraft:stone", 37);
        let dirt5 = stack("minecraft:dirt", 5);
        session.set_hotbar_slot(0, Some(stone37.clone()));
        session.set_hotbar_slot(8, Some(dirt5.clone()));

        session.press_chord(&[KeyCode::KeyC], KeyCode::Digit1);
        session.wait_loaded();
        session.wait_file_written();
        assert_eq!(session.selected(), Selected(START_SLOT));
        assert_eq!(session.take_selects(), []);
        assert_eq!(session.take_loads(), EMPTY_LOADS);
        assert_eq!(
            session.overlay_text().as_deref(),
            Some("Item hotbar saved (restore with X + 1)")
        );
        let raw = std::fs::read(&session.path).unwrap();
        assert_eq!(&raw[..3], &[0x0A, 0x00, 0x00]);

        session.clear_overlay();
        session.set_hotbar_slot(0, Some(stack("minecraft:oak_planks", 2)));
        session.press_chord(&[KeyCode::KeyC, KeyCode::KeyX], KeyCode::Digit1);
        let expected_row: [HotbarSlotWrite; HOTBAR_SLOTS] = [
            HotbarSlotWrite::Set(Some(stone37)),
            HotbarSlotWrite::Set(None),
            HotbarSlotWrite::Set(None),
            HotbarSlotWrite::Set(None),
            HotbarSlotWrite::Set(None),
            HotbarSlotWrite::Set(None),
            HotbarSlotWrite::Set(None),
            HotbarSlotWrite::Set(None),
            HotbarSlotWrite::Set(Some(dirt5)),
        ];
        assert_eq!(session.take_loads(), std::slice::from_ref(&expected_row));
        assert_eq!(session.overlay_text(), None);
        assert_eq!(session.selected(), Selected(START_SLOT));
        assert_eq!(session.take_selects(), []);

        session.press_chord(&[KeyCode::KeyX], KeyCode::Digit1);
        assert_eq!(session.take_loads(), [expected_row]);
        assert_eq!(session.selected(), Selected(START_SLOT));
        assert_eq!(session.take_selects(), []);

        for slot in 0..HOTBAR_SLOTS {
            session.set_hotbar_slot(slot as u16, None);
        }
        session.press_chord(&[KeyCode::KeyC], KeyCode::Digit1);
        assert_eq!(
            session.overlay_text().as_deref(),
            Some("Item hotbar saved (restore with X + 1)")
        );
        session.press_chord(&[KeyCode::KeyX], KeyCode::Digit1);
        assert_eq!(
            session.take_loads(),
            [core::array::from_fn(|_| HotbarSlotWrite::Set(None))]
        );
        let ActivatorSession { app, path, .. } = session;
        drop(app);
        #[cfg(not(target_family = "wasm"))]
        assert_eq!(std::fs::read(&path).unwrap(), all_empty_hotbar_nbt());
        if let Some(dir) = path.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn non_creative_and_spectator_ignore_toolbar_activators_and_pending_save_rechecks_mode() {
        let mut session = ActivatorSession::new("modes", GameMode::Spectator);
        session.press_chord(&[KeyCode::KeyC], KeyCode::Digit1);
        session.press_chord(&[KeyCode::KeyX], KeyCode::Digit1);
        assert_eq!(session.take_loads(), EMPTY_LOADS);
        assert_eq!(session.take_selects(), []);
        assert_eq!(session.overlay_text(), None);

        session.set_mode(GameMode::Survival);
        session.press_chord(&[KeyCode::KeyC], KeyCode::Digit1);
        assert_eq!(session.take_loads(), EMPTY_LOADS);
        assert_eq!(session.take_selects(), [SelectSlot::Slot(0)]);
        assert_eq!(session.selected(), Selected(0));
        assert_eq!(session.overlay_text(), None);
        session.press_chord(&[KeyCode::KeyX], KeyCode::Digit2);
        assert_eq!(session.take_loads(), EMPTY_LOADS);
        assert_eq!(session.take_selects(), [SelectSlot::Slot(1)]);
        assert_eq!(session.selected(), Selected(1));
        assert_eq!(session.overlay_text(), None);

        session.set_mode(GameMode::Creative);
        session.set_hotbar_slot(0, Some(stack("minecraft:stone", 11)));
        session.press_chord(&[KeyCode::KeyC], KeyCode::Digit1);
        session.set_mode(GameMode::Survival);
        session.wait_loaded();
        session.app.update();
        assert_eq!(session.overlay_text(), None);
        assert!(!session.path.exists());
        session.cleanup_dir();
    }
}
