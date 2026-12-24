use bevy_app::{App, Last};
use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_core::{Direction, Look};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::{Rotation, Transform};
use mcrs_minecraft_engine_entity_data::{InteractionHeight, InteractionWidth};
use mcrs_minecraft_engine_entity_motion::still_body;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_host::BirthClockPlugin;
use mcrs_minecraft_engine_item::{HolderCommandsExt, Stacks};
use mcrs_minecraft_engine_player::{
    ItemCooldowns, UseEntityRequest, UseItemCheck, UseItemRefusal, UseItemRequest, UseItemState,
    UsedEntity,
};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_registries::install_item_table;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind::Interaction;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_field::{Hand, LpVec3};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundClientTickEnd, ServerboundInteract, ServerboundPlayerLoaded, ServerboundUseItem,
    ServerboundUseItemOn,
};
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_server::{
    VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin,
};
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;
use mcrs_voxel::BlockPos;

use super::swing::saved_stack;
use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::{Captured, Out, capture, ticks};

const ALICE: Uuid = Uuid::from_u128(111);
const BOB: Uuid = Uuid::from_u128(222);
const MAIN: Hand = Hand::Main;
const OFF: Hand = Hand::Off;
const OPEN: UseItemState = UseItemState::Open;
const CLAIMED: UseItemState = UseItemState::Claimed;
const STICK: &str = r#"{id:"minecraft:stick"}"#;
const GROUPED_STICK: &str = r#"{id:"minecraft:stick",components:{"minecraft:use_cooldown":{seconds:1.0f,cooldown_group:"test:wand"}}}"#;
const GROUPED_STONE: &str = r#"{id:"minecraft:stone",components:{"minecraft:use_cooldown":{seconds:1.0f,cooldown_group:"test:wand"}}}"#;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    Check {
        hand: Hand,
        target: Option<Entity>,
        held: bool,
    },
    Entity(Hand, UseItemState),
    Item(Hand, UseItemState),
}

#[derive(Resource, Default)]
struct Log {
    seen: Vec<Seen>,
    points: Vec<UsedEntity>,
    looks: Vec<Rotation>,
}

#[derive(Resource, Default)]
struct ClaimedHand(Option<Hand>);

fn see_check(mut check: On<UseItemCheck>, claimed: Res<ClaimedHand>, mut log: ResMut<Log>) {
    let request = *check.request();
    log.seen.push(Seen::Check {
        hand: request.hand,
        target: request.target.map(|target| target.entity),
        held: request.held,
    });
    log.points.extend(request.target);
    log.looks.push(request.rotation);
    if claimed.0 == Some(request.hand) {
        assert!(check.event_mut().claim(), "the first claim succeeds");
        assert!(!check.event_mut().claim(), "the second claim fails");
    }
}

fn see_entity(request: On<UseEntityRequest>, mut log: ResMut<Log>) {
    log.seen.push(Seen::Entity(request.hand, request.state()));
}

fn see_item(request: On<UseItemRequest>, mut log: ResMut<Log>) {
    log.seen.push(Seen::Item(request.hand, request.state()));
}

fn recorder(app: &mut App) {
    app.init_resource::<Log>()
        .init_resource::<ClaimedHand>()
        .init_resource::<Captured>()
        .add_observer(see_check)
        .add_observer(see_entity)
        .add_observer(see_item)
        .add_systems(Last, capture);
}

#[derive(Clone, Copy, Debug)]
enum Sent {
    Interact(Hand),
    UseItem(Hand),
    UseItemOn(Hand),
    TickEnd,
}
use Sent::{Interact as I, TickEnd, UseItem as U, UseItemOn as B};

struct Scene {
    server: PlayServer,
    alice: Entity,
    player: Entity,
    bob: Entity,
    bob_player: Entity,
    target: Entity,
}

impl Scene {
    fn start() -> Self {
        let mut app = host_app::make_host_app();
        install_item_table(app.world_mut(), test_item_table()).unwrap();
        app.add_plugins((
            BirthClockPlugin,
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaItemEntityPlugin,
            InventoryPersistencePlugin,
        ));
        app.add_dimension_plugin(recorder);
        let mut server = PlayServer::start(app, &[], 0);
        load_stone_column(&mut server);
        let (alice, _) = server.join(ALICE, "Alice");
        let (bob, _) = server.join(BOB, "Bob");
        server.queue(alice, &ServerboundPlayerLoaded);
        server.queue(bob, &ServerboundPlayerLoaded);
        let _ = server.ticks_all(2);
        let player = server.player(alice);
        let bob_player = server.player(bob);
        let mut scene = Self {
            server,
            alice,
            player,
            bob,
            bob_player,
            target: Entity::PLACEHOLDER,
        };
        scene.target = scene.place_interaction(1, DVec3::new(0.0, 0.0, 2.0), 1.0);
        scene
    }

    fn eye_feet(&mut self) -> DVec3 {
        let world = self.server.world();
        world.get::<Transform>(self.player).unwrap().translation
    }

    fn place_interaction(&mut self, key: u128, offset: DVec3, width: f32) -> Entity {
        let at = self.eye_feet() + offset;
        let entity = self
            .server
            .world()
            .spawn((
                Interaction,
                still_body(EntityUuid::from_u128(key), at, OrientationState::default()),
                InteractionWidth(width),
                InteractionHeight(2.0),
            ))
            .id();
        let _ = self.server.ticks_all(2);
        entity
    }

    fn hold(&mut self, main: Option<&str>, off: Option<&str>) {
        let table = test_item_table();
        let world = self.server.world();
        let mut slots = vec![None; world.get::<Slots>(self.player).unwrap().len()];
        slots[0] = main.map(|stack| saved_stack(&table, stack));
        slots[usize::from(OFF_HAND)] = off.map(|stack| saved_stack(&table, stack));
        world.commands().entity(self.player).load_inventory(slots);
        world.flush();
    }

    fn network_id(&mut self, target: Entity) -> i32 {
        for anchor in [self.alice, self.bob] {
            if self.server.player(anchor) == target {
                return player_network_id(self.server.session_of(anchor).unwrap());
            }
        }
        wire_id(self.server.world().get::<MotionId>(target).unwrap().0).0
    }

    fn interact(&mut self, target: Entity, hand: Hand, location: DVec3) {
        let id = self.network_id(target);
        self.server.queue(
            self.alice,
            &ServerboundInteract {
                entity_id: VarInt(id),
                hand,
                location: LpVec3(location),
                using_secondary_action: false,
            },
        );
    }

    fn use_item(&mut self, hand: Hand, sequence: i32, look: Look) {
        self.server.queue(
            self.alice,
            &ServerboundUseItem {
                hand,
                sequence: VarInt(sequence),
                look,
            },
        );
    }

    fn send(&mut self, packets: &[Sent]) {
        for &packet in packets {
            match packet {
                Sent::Interact(hand) => {
                    self.interact(self.target, hand, DVec3::new(0.0, 1.0, -0.5));
                }
                Sent::UseItem(hand) => self.use_item(hand, 1, Look::default()),
                Sent::UseItemOn(hand) => self.server.queue(
                    self.alice,
                    &ServerboundUseItemOn {
                        hand,
                        block_pos: BlockPos::new(8, 63, 8),
                        face: Direction::Up,
                        cursor_x: 0.5,
                        cursor_y: 1.0,
                        cursor_z: 0.5,
                        inside_block: false,
                        world_border_hit: false,
                        sequence: VarInt(1),
                    },
                ),
                Sent::TickEnd => self.server.queue(self.alice, &ServerboundClientTickEnd),
            }
        }
    }

    fn seen(&mut self) -> Vec<Seen> {
        for _ in 0..6 {
            self.server.queue(self.alice, &ServerboundClientTickEnd);
        }
        let _ = self.server.ticks_all(1);
        std::mem::take(&mut self.server.world().resource_mut::<Log>().seen)
    }

    fn check(&self, hand: Hand, on_target: bool) -> Seen {
        Seen::Check {
            hand,
            target: on_target.then_some(self.target),
            held: false,
        }
    }
}

struct Hands {
    main: Option<&'static str>,
    off: Option<&'static str>,
}

#[test]
fn itu_evt_001_a_click_gives_one_check_event_for_each_hand_that_holds_an_item() {
    let mut scene = Scene::start();
    let main_only = || Hands {
        main: Some(STICK),
        off: None,
    };
    let both = || Hands {
        main: Some(STICK),
        off: Some(STICK),
    };
    let on = |hand| scene.check(hand, true);
    let off = |hand| scene.check(hand, false);
    let rows = [
        (
            "an entity",
            main_only(),
            vec![I(MAIN), U(MAIN), I(OFF)],
            vec![on(MAIN), Seen::Entity(MAIN, OPEN), Seen::Item(MAIN, OPEN)],
        ),
        (
            "an entity with empty hands",
            Hands {
                main: None,
                off: None,
            },
            vec![I(MAIN), I(OFF)],
            vec![on(MAIN), Seen::Entity(MAIN, OPEN)],
        ),
        (
            "the air",
            main_only(),
            vec![U(MAIN)],
            vec![off(MAIN), Seen::Item(MAIN, OPEN)],
        ),
        (
            "a block",
            main_only(),
            vec![B(MAIN), U(MAIN), B(OFF)],
            vec![off(MAIN), Seen::Item(MAIN, OPEN)],
        ),
        (
            "an entity with an item in both hands",
            both(),
            vec![I(MAIN), U(MAIN), I(OFF), U(OFF)],
            vec![
                on(MAIN),
                Seen::Entity(MAIN, OPEN),
                Seen::Item(MAIN, OPEN),
                on(OFF),
                Seen::Entity(OFF, OPEN),
                Seen::Item(OFF, OPEN),
            ],
        ),
        (
            "two clicks on the air",
            main_only(),
            vec![U(MAIN), TickEnd, U(MAIN)],
            vec![
                off(MAIN),
                Seen::Item(MAIN, OPEN),
                off(MAIN),
                Seen::Item(MAIN, OPEN),
            ],
        ),
    ];
    for (name, hands, packets, expected) in rows {
        scene.hold(hands.main, hands.off);
        scene.send(&packets);
        assert_eq!(scene.seen(), expected, "{name}");
    }
}

#[test]
fn itu_evt_002_a_claim_covers_the_later_steps_of_the_click_and_not_the_next_click() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), Some(STICK));
    scene.server.world().resource_mut::<ClaimedHand>().0 = Some(MAIN);

    scene.send(&[I(MAIN), U(MAIN), I(OFF), U(OFF), TickEnd, U(OFF)]);

    let expected = [
        scene.check(MAIN, true),
        Seen::Entity(MAIN, CLAIMED),
        Seen::Item(MAIN, CLAIMED),
        Seen::Entity(OFF, CLAIMED),
        Seen::Item(OFF, CLAIMED),
        scene.check(OFF, false),
        Seen::Item(OFF, OPEN),
    ];
    assert_eq!(scene.seen(), expected);
}

#[test]
fn itu_clk_004_a_click_4_client_ticks_after_the_last_one_is_held() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
    scene.send(&[U(MAIN), TickEnd, TickEnd, TickEnd, TickEnd, U(MAIN)]);
    let held: Vec<bool> = scene
        .seen()
        .into_iter()
        .filter_map(|seen| match seen {
            Seen::Check { held, .. } => Some(held),
            _ => None,
        })
        .collect();
    assert_eq!(held, [false, true]);
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Nothing,
    Mode(GameMode),
    BobMode(GameMode),
    KillBob,
    Cooldown,
}

#[test]
fn itu_ref_002_a_refused_step_gives_its_reason_and_no_check_event() {
    use UseItemRefusal::{Cooldown, Reach, Spectator, Target};
    let refused = |reason| UseItemState::Refused(reason);
    let mut scene = Scene::start();
    let near = scene.target;
    let far = scene.place_interaction(2, DVec3::new(0.0, 0.0, 8.0), 1.0);
    let wide = scene.place_interaction(3, DVec3::new(0.0, 0.0, 8.0), 6.0);
    let (player, bob) = (scene.player, scene.bob_player);
    let beside = scene.eye_feet() + DVec3::X;
    scene
        .server
        .world()
        .get_mut::<Transform>(bob)
        .unwrap()
        .translation = beside;
    let feet = DVec3::ZERO;
    let rows = [
        (Change::Nothing, near, feet, OPEN),
        (Change::Nothing, wide, DVec3::NEG_Z * 3.0, OPEN),
        (Change::Nothing, far, feet, refused(Reach)),
        (Change::Nothing, near, DVec3::Z * 100.0, refused(Reach)),
        (Change::Nothing, player, feet, refused(Target)),
        (Change::Nothing, bob, feet, OPEN),
        (
            Change::BobMode(GameMode::Spectator),
            bob,
            feet,
            refused(Target),
        ),
        (Change::BobMode(GameMode::Survival), bob, feet, OPEN),
        (Change::KillBob, bob, feet, refused(Target)),
        (
            Change::Mode(GameMode::Spectator),
            near,
            feet,
            refused(Spectator),
        ),
        (Change::Mode(GameMode::Survival), near, feet, OPEN),
        (Change::Cooldown, near, feet, refused(Cooldown)),
    ];
    scene.hold(Some(STICK), None);
    for (change, target, location, state) in rows {
        let world = scene.server.world();
        match change {
            Change::Nothing => {}
            Change::Mode(mode) => scene.server.set_game_mode(player, mode),
            Change::BobMode(mode) => scene.server.set_game_mode(bob, mode),
            Change::KillBob => host_app::set_health(world, bob, 0.0),
            Change::Cooldown => start_cooldown(world, player, 100),
        }
        let _ = scene.server.ticks_all(2);
        scene.interact(target, MAIN, location);
        let seen = scene.seen();
        let check = Seen::Check {
            hand: MAIN,
            target: Some(target),
            held: false,
        };
        let expected: Vec<Seen> = (state == OPEN)
            .then_some(check)
            .into_iter()
            .chain([Seen::Entity(MAIN, state)])
            .collect();
        assert_eq!(seen, expected, "{change:?}, {target}, {location}");
    }
}

fn start_cooldown(world: &mut World, player: Entity, ticks: u32) {
    let now = world.resource::<BirthClock>().0;
    let stack = world.get::<Slots>(player).unwrap().get(0).unwrap();
    let mut cooldowns = world.get::<ItemCooldowns>(player).unwrap().clone();
    cooldowns.start(&Stacks::view_in(world, stack).unwrap(), now, ticks);
    world.entity_mut(player).insert(cooldowns);
}

#[test]
fn itu_cdn_001_a_cooldown_refuses_the_items_of_its_group_until_its_end_tick() {
    let refused = UseItemState::Refused(UseItemRefusal::Cooldown);
    for (name, started, used, waited, state) in [
        ("the same item", STICK, STICK, 0, refused),
        ("the same item after the end", STICK, STICK, 5, OPEN),
        (
            "an item of the same group",
            GROUPED_STICK,
            GROUPED_STONE,
            0,
            refused,
        ),
        ("an item of no group", GROUPED_STICK, STICK, 0, OPEN),
    ] {
        let mut scene = Scene::start();
        scene.hold(Some(started), None);
        start_cooldown(scene.server.world(), scene.player, 4);
        scene.hold(Some(used), None);
        let _ = scene.server.ticks_all(waited);
        scene.send(&[U(MAIN)]);
        let last = scene.seen().pop();
        assert_eq!(last, Some(Seen::Item(MAIN, state)), "{name}");
    }
}

#[test]
fn itu_ref_001_a_client_that_has_not_loaded_the_level_uses_nothing() {
    let mut scene = Scene::start();
    let world = scene.server.world();
    host_app::set_health(world, scene.player, 0.0);
    let _ = ticks(&mut scene.server, 2);
    scene.send(&[I(MAIN), U(MAIN)]);
    let out = ticks(&mut scene.server, 2);
    assert_eq!(scene.seen(), []);
    assert!(!out.iter().any(|out| matches!(out, Out::Ack(_))));
}

#[test]
fn itu_evt_001_the_check_event_has_the_point_and_the_look() {
    let mut scene = Scene::start();
    let location = DVec3::new(0.25, 1.5, -0.5);
    scene.interact(scene.target, MAIN, location);
    scene.server.queue(scene.alice, &ServerboundClientTickEnd);
    scene.use_item(
        MAIN,
        1,
        Look {
            yaw: 30.0,
            pitch: -20.0,
        },
    );
    scene.server.queue(scene.alice, &ServerboundClientTickEnd);
    scene.use_item(
        MAIN,
        2,
        Look {
            yaw: f32::NAN,
            pitch: 0.0,
        },
    );
    let last = scene.seen().pop();
    assert_eq!(
        last,
        Some(Seen::Item(
            MAIN,
            UseItemState::Refused(UseItemRefusal::Look)
        ))
    );
    let position = scene.eye_feet() + DVec3::new(0.0, 0.0, 2.0);
    let target = scene.target;
    let log = scene.server.world().resource::<Log>();
    assert_eq!(log.points.len(), 1);
    assert_eq!(log.points[0].entity, target);
    assert!(
        log.points[0].point.abs_diff_eq(position + location, 1.0E-4),
        "{}",
        log.points[0].point
    );
    assert_eq!(log.looks.last(), Some(&Rotation::new(30.0, -20.0)));
}

#[test]
fn itu_ack_001_the_uses_of_a_tick_share_one_acknowledgement_with_the_highest_sequence() {
    let mut scene = Scene::start();
    let _ = ticks(&mut scene.server, 1);
    scene
        .server
        .set_game_mode(scene.player, GameMode::Spectator);
    for sequence in [5, 9, 7] {
        scene.use_item(MAIN, sequence, Look::default());
    }
    let session = scene.server.session_of(scene.alice).unwrap();
    let acks: Vec<_> = ticks(&mut scene.server, 2)
        .into_iter()
        .filter_map(|out| match out {
            Out::Ack(ack) => Some((ack.session, ack.sequence)),
            _ => None,
        })
        .collect();
    assert_eq!(acks, [(session, 9)]);
}
