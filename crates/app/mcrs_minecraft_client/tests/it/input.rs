use bevy::input::mouse::{AccumulatedMouseMotion, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use mcrs_minecraft_client::input::ClientInputPlugin;
use mcrs_minecraft_client_camera::CursorFocus;
use mcrs_minecraft_client_local_player::block_breaking::BlockBreakingPlugin;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_player::MovementInput;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_client_world::attack_input::{AttackInput, AttackInputSet};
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

fn touch_attack(attack: ResMut<AttackInput>) {
    let _ = attack.into_inner();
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
            BlockBreakingPlugin,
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
                touch_attack.in_set(AttackInputSet::InterceptInterface),
                touch_attack.in_set(AttackInputSet::InterceptWorld),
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

#[cfg(not(target_family = "wasm"))]
mod attack_intercept {
    use super::*;
    use bevy::input::{ButtonState, mouse::MouseButtonInput};
    use bevy::math::DVec3;
    use bevy::time::TimeUpdateStrategy;
    use mcrs_minecraft_client_column::{AIR, Column, Section};
    use mcrs_minecraft_client_column_cache::{BlockPredictions, ColumnStore};
    use mcrs_minecraft_client_local_player::local_player_plugin::LocalPlayerPlugin;
    use mcrs_minecraft_client_player::ClientPlayerPlugin;
    use mcrs_minecraft_client_session_fixtures::{Joined, joined, login, receive};
    use mcrs_minecraft_engine_entity::{Rotation, Transform as PhysicsTransform};
    use mcrs_minecraft_protocol::{Decode, Packet};
    use mcrs_minecraft_protocol_field::player::PlayerAction;
    use mcrs_minecraft_protocol_serverbound::serverbound::{
        ServerboundClientTickEnd, ServerboundPlayerAction, ServerboundPunch,
    };
    use mcrs_minecraft_registries::CurrentRegistries;
    use mcrs_minecraft_registry_fixtures::{blocks, test_registries};
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos};

    #[derive(Resource, Default)]
    struct AttackInterceptors {
        claim_by: ClaimBy,
        seen_by_world: AttackInput,
        seen_after_fixed: AttackInput,
    }

    fn claim(attack: &mut AttackInput) {
        let _ = attack.take();
        attack.down = false;
    }

    fn intercept_interface(interceptors: Res<AttackInterceptors>, mut attack: ResMut<AttackInput>) {
        if interceptors.claim_by == ClaimBy::Interface {
            claim(&mut attack);
        }
    }

    fn intercept_world(mut state: ResMut<AttackInterceptors>, mut attack: ResMut<AttackInput>) {
        state.seen_by_world = *attack;
        if state.claim_by == ClaimBy::World {
            claim(&mut attack);
        }
    }

    fn read_after_fixed(mut state: ResMut<AttackInterceptors>, attack: Res<AttackInput>) {
        state.seen_after_fixed = *attack;
    }

    #[derive(Clone, Copy)]
    enum MouseAction {
        Press,
        Hold,
        Release,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum AttackPacket {
        StartBreak(BlockPos),
        Punch,
    }

    const TARGET: BlockPos = BlockPos::new(8, 15, 8);
    const BELOW_TARGET: BlockPos = BlockPos::new(8, 14, 8);
    const LAYOUT: ColumnLayout = ColumnLayout::new(0, 2).expect("a column extent");
    const CLEAR: AttackInput = AttackInput {
        presses: 0,
        down: false,
        screen_open: false,
    };
    const PRESSED: AttackInput = AttackInput {
        presses: 1,
        down: true,
        screen_open: false,
    };
    const HELD: AttackInput = AttackInput {
        presses: 0,
        down: true,
        screen_open: false,
    };

    struct AttackSession {
        joined: Joined,
        window: Entity,
        stone: BlockStateId,
    }

    impl AttackSession {
        fn new() -> Self {
            let block_defs = blocks().clone();
            let stone = block_defs
                .default_state("minecraft:stone")
                .expect("the block definitions hold stone");
            let mut section = Section::air();
            section.blocks.fill(stone);
            section.states = vec![AIR, stone];
            let mut columns = ColumnStore::default();
            columns.enter(LAYOUT);
            columns.insert(
                ColumnPos::new(0, 0),
                Column::unlit(LAYOUT.min_section_y(), vec![Some(section), None]),
            );

            let mut app = App::new();
            app.add_plugins((
                bevy::time::TimePlugin,
                bevy::input::InputPlugin,
                GuiScreenPlugin,
                ClientPlayerPlugin,
                LocalPlayerPlugin,
                ClientWorldPlugin,
                HotbarSyncPlugin,
                BlockBreakingPlugin,
                ClientInputPlugin,
            ))
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<ClientOptions>()
            .init_resource::<CursorFocus>()
            .init_resource::<BlockPredictions>()
            .init_resource::<AttackInterceptors>()
            .insert_resource(block_defs)
            .insert_resource(columns)
            .insert_resource(CurrentRegistries::new(test_registries().clone()))
            .insert_resource(Time::<Fixed>::from_hz(20.0))
            .add_systems(
                RunFixedMainLoop,
                (
                    intercept_interface.in_set(AttackInputSet::InterceptInterface),
                    intercept_world.in_set(AttackInputSet::InterceptWorld),
                ),
            )
            .add_systems(Update, read_after_fixed);

            let cursor = CursorOptions {
                grab_mode: CursorGrabMode::Locked,
                ..default()
            };
            let window = app
                .world_mut()
                .spawn((PrimaryWindow, Window::default(), cursor))
                .id();
            let mut joined = joined(app).unwrap();
            let connection = joined.connection;
            let app = &mut joined.app;
            receive(app, connection, &login(GameMode::Creative).unwrap()).unwrap();
            let player = app
                .world_mut()
                .query_filtered::<Entity, With<LocalPlayer>>()
                .single(app.world())
                .unwrap();
            *app.world_mut().get_mut::<PhysicsTransform>(player).unwrap() = PhysicsTransform {
                translation: DVec3::new(8.5, 16.0, 8.5),
                rotation: Rotation::new(0.0, 90.0),
            };
            app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
            Self {
                joined,
                window,
                stone,
            }
        }

        fn frame(
            &mut self,
            action: MouseAction,
            claim_by: ClaimBy,
            fixed_ticks: u32,
        ) -> Vec<Vec<AttackPacket>> {
            let app = &mut self.joined.app;
            app.insert_resource(TimeUpdateStrategy::FixedTimesteps(fixed_ticks));
            let world = app.world_mut();
            world.resource_mut::<AttackInterceptors>().claim_by = claim_by;
            let state = match action {
                MouseAction::Press => Some(ButtonState::Pressed),
                MouseAction::Hold => None,
                MouseAction::Release => Some(ButtonState::Released),
            };
            if let Some(state) = state {
                world.write_message(MouseButtonInput {
                    button: MouseButton::Left,
                    state,
                    window: self.window,
                });
            }
            app.update();
            let mut ticks = vec![Vec::new()];
            while ticks.len() <= fixed_ticks as usize {
                let frame = self.joined.server.next_frame().unwrap();
                if frame.id == ServerboundPlayerAction::ID {
                    let packet = ServerboundPlayerAction::decode(&mut &frame.body[..]).unwrap();
                    if packet.action == PlayerAction::StartDestroyBlock {
                        ticks
                            .last_mut()
                            .unwrap()
                            .push(AttackPacket::StartBreak(packet.pos));
                    }
                } else if frame.id == ServerboundPunch::ID {
                    ticks.last_mut().unwrap().push(AttackPacket::Punch);
                } else if frame.id == ServerboundClientTickEnd::ID {
                    ticks.push(Vec::new());
                }
            }
            ticks.pop();
            ticks
        }

        fn seen(&self) -> (AttackInput, AttackInput) {
            let state = self.joined.app.world().resource::<AttackInterceptors>();
            (state.seen_by_world, state.seen_after_fixed)
        }

        fn block(&self, pos: BlockPos) -> BlockStateId {
            let store = self.joined.app.world().resource::<ColumnStore>();
            store.block_or_air(pos)
        }
    }

    #[test]
    fn an_attack_interceptor_claims_presses_and_holds_before_block_breaking() {
        let mut session = AttackSession::new();
        for (claim_by, expected_press, expected_hold) in [
            (ClaimBy::Interface, CLEAR, CLEAR),
            (ClaimBy::World, PRESSED, HELD),
        ] {
            assert_eq!(
                session.frame(MouseAction::Press, claim_by, 1),
                [vec![]],
                "{claim_by:?} claim blocks press packets"
            );
            assert_eq!(session.seen(), (expected_press, CLEAR));
            assert_eq!(session.block(TARGET), session.stone);

            assert_eq!(
                session.frame(MouseAction::Hold, claim_by, 2),
                [vec![], vec![]],
                "{claim_by:?} claim blocks held multi-tick step"
            );
            assert_eq!(session.seen(), (expected_hold, CLEAR));
            assert_eq!(session.block(TARGET), session.stone);

            assert_eq!(
                session.frame(MouseAction::Release, ClaimBy::Nobody, 1),
                [vec![]]
            );
        }

        assert_eq!(
            session.frame(MouseAction::Press, ClaimBy::Nobody, 2),
            [
                vec![AttackPacket::StartBreak(TARGET), AttackPacket::Punch],
                vec![AttackPacket::Punch],
            ],
            "unclaimed press reaches block breaking and drains presses once"
        );
        assert_eq!(session.seen(), (PRESSED, HELD));
        assert_eq!(session.block(TARGET), AIR);
        assert_eq!(session.block(BELOW_TARGET), session.stone);

        assert_eq!(
            session.frame(MouseAction::Release, ClaimBy::Nobody, 1),
            [vec![]]
        );
        assert_eq!(session.seen(), (CLEAR, CLEAR));
    }

    #[test]
    fn a_zero_tick_frame_keeps_only_unclaimed_presses_while_no_screen_is_open() {
        let mut session = AttackSession::new();
        assert!(
            session
                .frame(MouseAction::Press, ClaimBy::World, 0)
                .is_empty()
        );
        assert_eq!(session.seen(), (PRESSED, CLEAR));
        assert_eq!(
            session.frame(MouseAction::Release, ClaimBy::Nobody, 1),
            [vec![]]
        );
        assert_eq!(session.block(TARGET), session.stone);

        let screen_open = AttackInput {
            screen_open: true,
            ..CLEAR
        };
        for open_with_screen in [true, false] {
            assert!(
                session
                    .frame(MouseAction::Press, ClaimBy::Nobody, 0)
                    .is_empty()
            );
            assert_eq!(session.seen(), (PRESSED, PRESSED));
            let world = session.joined.app.world_mut();
            let screen = open_with_screen.then(|| world.spawn(ScreenEntry::default()).id());
            if !open_with_screen {
                world
                    .get_mut::<CursorOptions>(session.window)
                    .unwrap()
                    .grab_mode = CursorGrabMode::None;
            }
            assert!(
                session
                    .frame(MouseAction::Hold, ClaimBy::Nobody, 0)
                    .is_empty()
            );
            assert_eq!(session.seen(), (screen_open, screen_open));
            let world = session.joined.app.world_mut();
            if let Some(screen) = screen {
                world.despawn(screen);
            } else {
                world
                    .get_mut::<CursorOptions>(session.window)
                    .unwrap()
                    .grab_mode = CursorGrabMode::Locked;
            }
            assert_eq!(
                session.frame(MouseAction::Release, ClaimBy::Nobody, 1),
                [vec![]]
            );
            assert_eq!(session.seen().0, CLEAR);
            assert_eq!(session.block(TARGET), session.stone);
        }

        assert!(
            session
                .frame(MouseAction::Press, ClaimBy::Nobody, 0)
                .is_empty()
        );
        assert_eq!(session.seen(), (PRESSED, PRESSED));
        assert_eq!(session.block(TARGET), session.stone);
        assert_eq!(
            session.frame(MouseAction::Release, ClaimBy::Nobody, 1),
            [vec![AttackPacket::StartBreak(TARGET), AttackPacket::Punch]]
        );
        assert_eq!(session.block(TARGET), AIR);
    }
}
