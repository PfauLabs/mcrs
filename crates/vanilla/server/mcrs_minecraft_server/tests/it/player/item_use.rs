use bevy_app::{App, Last};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_core::{Direction, Look};
use mcrs_minecraft_engine_bus::{PacketPayload, PacketTarget};
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_damage::{Dying, RespawnRequest};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::{
    ChangeDimensionRequest, DimensionChangeCause, Rotation, Transform,
};
use mcrs_minecraft_engine_entity_data::{InteractionHeight, InteractionWidth};
use mcrs_minecraft_engine_entity_motion::still_body;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_host::BirthClockPlugin;
use mcrs_minecraft_engine_item::{HolderCommandsExt, Stacks};
use mcrs_minecraft_engine_item_use::{
    ActiveUse, ItemCooldowns, ItemUseCancelled, ItemUseCommandsExt, ItemUseReleased,
    UseEntityRequest, UseItemCheck, UseItemClaim, UseItemOnRequest, UseItemRefusal, UseItemRequest,
    UseItemState, UseStep, UsedEntity,
};
use mcrs_minecraft_engine_player_state::{UnloadedClient, player_network_id};
use mcrs_minecraft_engine_registries::install_item_table;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::InboundPlayerDespawn;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind::Interaction;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Decode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_field::{Hand, LpVec3};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundClientTickEnd, ServerboundInteract,
    ServerboundPlayerAction, ServerboundPlayerLoaded, ServerboundSetCarriedItem,
    ServerboundUseItem, ServerboundUseItemOn,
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
use crate::host_app::{self, PlayServer, own_body, replicated, sent_to};
use crate::support::{Captured, Out, capture, ticks};

const BLOCK: BlockPos = BlockPos::new(8, 63, 8);
const EMPTY: UseItemState = UseItemState::Refused(UseItemRefusal::EmptyHand);
const ALICE: Uuid = Uuid::from_u128(111);
const BOB: Uuid = Uuid::from_u128(222);
pub(super) const MAIN: Hand = Hand::Main;
const OFF: Hand = Hand::Off;
const OPEN: UseItemState = UseItemState::Open;
const CLAIMED: UseItemState = UseItemState::Claimed;
pub(super) const STICK: &str = r#"{id:"minecraft:stick"}"#;
const FIVE_STICKS: &str = r#"{id:"minecraft:stick",count:5}"#;
const STONE: &str = r#"{id:"minecraft:stone"}"#;
const GROUPED_STICK: &str = r#"{id:"minecraft:stick",components:{"minecraft:use_cooldown":{seconds:1.0f,cooldown_group:"test:wand"}}}"#;
const STICK_OF_STONE: &str = r#"{id:"minecraft:stick",components:{"minecraft:use_cooldown":{seconds:1.0f,cooldown_group:"minecraft:stone"}}}"#;
const GROUPED_STONE: &str = r#"{id:"minecraft:stone",components:{"minecraft:use_cooldown":{seconds:1.0f,cooldown_group:"test:wand"}}}"#;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Seen {
    Check {
        hand: Hand,
        target: Option<Clicked>,
        held: bool,
    },
    Entity(Hand, UseItemState),
    Block(Hand, UseItemState),
    Item(Hand, UseItemState),
    Released(Hand, u64),
    Cancelled(Hand, u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Clicked {
    Entity(Entity),
    Block(BlockPos),
}

#[derive(Resource, Default)]
struct Log {
    seen: Vec<Seen>,
    points: Vec<UsedEntity>,
    looks: Vec<Rotation>,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
enum Plan {
    #[default]
    Watch,
    Claim(Hand),
    Start(Hand),
    ClaimAndCool,
    SpendAndStart,
    StartAndSpend,
    StartAndFinish,
    StartAndWatch,
}

fn see_check(check: On<UseItemCheck>, mut log: ResMut<Log>) {
    let request = *check.request();
    let target = match request.step {
        UseStep::Entity(target) => {
            log.points.push(target);
            Some(Clicked::Entity(target.entity))
        }
        UseStep::Block(target) => Some(Clicked::Block(target.pos)),
        UseStep::Item => None,
    };
    log.seen.push(Seen::Check {
        hand: request.hand,
        target,
        held: request.held,
    });
    log.looks.push(request.rotation);
}

fn answer_claim(mut claim: On<UseItemClaim>, plan: Res<Plan>, mut commands: Commands) {
    let request = *claim.request();
    let user = request.entity;
    match *plan {
        Plan::Claim(hand) if hand == request.hand => {}
        Plan::Start(hand) if hand == request.hand => {
            commands.entity(user).start_item_use(hand);
        }
        Plan::ClaimAndCool => {
            commands.queue(move |world: &mut World| start_cooldown(world, user, 100));
        }
        Plan::SpendAndStart => {
            if let Some(stack) = request.stack {
                commands.entity(stack).despawn();
            }
            commands.entity(user).start_item_use(request.hand);
        }
        Plan::StartAndSpend | Plan::StartAndFinish | Plan::StartAndWatch => {
            commands.entity(user).start_item_use(request.hand);
        }
        _ => return,
    }
    assert!(claim.event_mut().claim(), "the first claim succeeds");
    assert!(!claim.event_mut().claim(), "the second claim fails");
}

fn see_block(request: On<UseItemOnRequest>, mut log: ResMut<Log>) {
    log.seen.push(Seen::Block(request.hand, request.state()));
}

fn see_release(release: On<ItemUseReleased>, mut log: ResMut<Log>) {
    log.seen.push(Seen::Released(release.hand, release.ticks));
}

fn see_cancel(cancel: On<ItemUseCancelled>, mut log: ResMut<Log>) {
    log.seen.push(Seen::Cancelled(cancel.hand, cancel.ticks));
}

fn see_entity(request: On<UseEntityRequest>, mut log: ResMut<Log>) {
    log.seen.push(Seen::Entity(request.hand, request.state()));
}

fn see_item(request: On<UseItemRequest>, mut log: ResMut<Log>) {
    log.seen.push(Seen::Item(request.hand, request.state()));
}

fn end_the_use_of_another_plugin(
    request: On<UseItemRequest>,
    plan: Res<Plan>,
    mut users: Query<(&mut ActiveUse, &Slots)>,
    mut commands: Commands,
) {
    let (mut active, slots) = users.get_mut(request.entity).unwrap();
    match *plan {
        Plan::StartAndSpend => commands.entity(slots.get(0).unwrap()).despawn(),
        Plan::StartAndFinish => assert!(active.finish().is_some()),
        Plan::StartAndWatch => {
            let mode = PlayerGameMode(GameMode::Spectator);
            commands.entity(request.entity).insert(mode);
        }
        _ => {}
    }
}

fn recorder(app: &mut App) {
    app.init_resource::<Log>()
        .init_resource::<Plan>()
        .init_resource::<Captured>()
        .add_observer(see_check)
        .add_observer(answer_claim)
        .add_observer(see_entity)
        .add_observer(see_block)
        .add_observer(see_item)
        .add_observer(end_the_use_of_another_plugin)
        .add_observer(see_release)
        .add_observer(see_cancel)
        .add_systems(Last, capture);
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Sent {
    Interact(Hand),
    UseItem(Hand),
    UseItemOn(Hand),
    TickEnd,
    Action(PlayerAction),
    Select(u8),
}
use Sent::{Action, Interact as I, Select, TickEnd, UseItem as U, UseItemOn as B};

pub(super) struct Scene {
    pub(super) server: PlayServer,
    alice: Entity,
    pub(super) player: Entity,
    bob: Entity,
    bob_player: Entity,
    target: Entity,
}

impl Scene {
    fn start() -> Self {
        Self::start_with(|_| {})
    }

    pub(super) fn start_with(plugins: fn(&mut App)) -> Self {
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
        app.add_dimension_plugin(plugins);
        let dimensions = [
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ];
        let mut server = PlayServer::start_in(app, &dimensions, &[], 0);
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
        scene.accept_teleport();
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
        self.server.world().resource_mut::<Captured>().0.clear();
        entity
    }

    pub(super) fn hold(&mut self, main: Option<&str>, off: Option<&str>) {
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

    fn plan(&mut self, plan: Plan) {
        *self.server.world().resource_mut::<Plan>() = plan;
    }

    fn use_item_on(&mut self, hand: Hand, block_pos: BlockPos) {
        self.server.queue(
            self.alice,
            &ServerboundUseItemOn {
                hand,
                block_pos,
                face: Direction::Up,
                cursor_x: 0.5,
                cursor_y: 1.0,
                cursor_z: 0.5,
                inside_block: false,
                world_border_hit: false,
                sequence: VarInt(1),
            },
        );
    }

    fn accept_teleport(&mut self) {
        let player = self.server.player(self.alice);
        let (id, position) = host_app::pending_teleport(self.server.world(), player).unwrap();
        self.server.queue(
            self.alice,
            &ServerboundAcceptTeleportation {
                teleport_id: VarInt(id),
                position: position.into(),
                look: Look::default(),
            },
        );
        let _ = self.server.ticks_all(1);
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

    pub(super) fn send(&mut self, packets: &[Sent]) {
        for &packet in packets {
            match packet {
                Sent::Interact(hand) => {
                    self.interact(self.target, hand, DVec3::new(0.0, 1.0, -0.5));
                }
                Sent::UseItem(hand) => self.use_item(hand, 1, Look::default()),
                Sent::UseItemOn(hand) => self.use_item_on(hand, BLOCK),
                Sent::TickEnd => self.server.queue(self.alice, &ServerboundClientTickEnd),
                Sent::Action(action) => self.server.queue(
                    self.alice,
                    &ServerboundPlayerAction {
                        action,
                        pos: BlockPos::new(0, 0, 0),
                        direction: Direction::Down,
                        sequence: VarInt(0),
                    },
                ),
                Sent::Select(slot) => self.server.queue(
                    self.alice,
                    &ServerboundSetCarriedItem {
                        slot: u16::from(slot),
                    },
                ),
            }
        }
    }

    fn seen(&mut self) -> Vec<Seen> {
        for _ in 0..6 {
            self.server.queue(self.alice, &ServerboundClientTickEnd);
        }
        let _ = self.server.ticks_all(1);
        self.take_seen()
    }

    fn check_block(&self, hand: Hand) -> Seen {
        Seen::Check {
            hand,
            target: Some(Clicked::Block(BLOCK)),
            held: false,
        }
    }

    fn check(&self, hand: Hand, on_target: bool) -> Seen {
        Seen::Check {
            hand,
            target: on_target.then_some(Clicked::Entity(self.target)),
            held: false,
        }
    }

    pub(super) fn take_seen(&mut self) -> Vec<Seen> {
        std::mem::take(&mut self.server.world().resource_mut::<Log>().seen)
    }

    fn end(&mut self, end: End) {
        let player = self.player;
        let dim = self.server.dim;
        match end {
            End::Send(packets) => self.send(packets),
            End::Replace => self.hold(Some(STICK), None),
            End::Spend => {
                let world = self.server.world();
                let stack = world.get::<Slots>(player).unwrap().get(0).unwrap();
                world.entity_mut(stack).insert(Count::new(4).unwrap());
            }
            End::Finish => {
                let mut active = self.server.world().get_mut::<ActiveUse>(player).unwrap();
                assert!(active.finish().is_some());
            }
            End::Watch => self.server.set_game_mode(player, GameMode::Spectator),
            End::WatchAndRelease => {
                self.server.set_game_mode(player, GameMode::Spectator);
                self.send(&[Action(PlayerAction::ReleaseUseItem)]);
            }
            End::Forget => {
                let world = self.server.world();
                world.entity_mut(player).remove::<ActiveUse>();
            }
            End::DropSlots => {
                self.server.world().entity_mut(player).remove::<Slots>();
            }
            End::Die => host_app::set_health(self.server.world(), player, 0.0),
            End::Leave => {
                let session = self.server.session_of(self.alice).unwrap();
                self.server
                    .submit_to(dim, ToDim::Despawn(InboundPlayerDespawn { session }));
            }
            End::ChangeDimension => {
                let world = self.server.world();
                let transform = *world.get::<Transform>(player).unwrap();
                world
                    .resource_mut::<Messages<ChangeDimensionRequest>>()
                    .write(ChangeDimensionRequest {
                        player,
                        to: "minecraft:the_end".parse().unwrap(),
                        transform,
                        cause: DimensionChangeCause::Travel,
                    });
            }
        }
    }

    fn outputs(&mut self) -> Vec<Out> {
        ticks(&mut self.server, 2)
    }
}

struct Hands {
    main: Option<&'static str>,
    off: Option<&'static str>,
}

#[test]
fn itu_evt_001_each_step_that_is_not_refused_gives_one_check_event() {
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
    let on_block = |hand| Seen::Check {
        hand,
        target: Some(Clicked::Block(BLOCK)),
        held: false,
    };
    let rows = [
        (
            "an entity",
            main_only(),
            vec![I(MAIN), U(MAIN), I(OFF)],
            vec![
                on(MAIN),
                Seen::Entity(MAIN, OPEN),
                off(MAIN),
                Seen::Item(MAIN, OPEN),
                Seen::Entity(OFF, EMPTY),
            ],
        ),
        (
            "an entity with empty hands",
            Hands {
                main: None,
                off: None,
            },
            vec![I(MAIN), I(OFF)],
            vec![on(MAIN), Seen::Entity(MAIN, OPEN), Seen::Entity(OFF, EMPTY)],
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
            vec![
                on_block(MAIN),
                Seen::Block(MAIN, OPEN),
                off(MAIN),
                Seen::Item(MAIN, OPEN),
                Seen::Block(OFF, EMPTY),
            ],
        ),
        (
            "a block with an empty hand",
            Hands {
                main: None,
                off: Some(STICK),
            },
            vec![B(MAIN), B(OFF)],
            vec![
                on_block(MAIN),
                Seen::Block(MAIN, OPEN),
                on_block(OFF),
                Seen::Block(OFF, OPEN),
            ],
        ),
        (
            "an entity with an item in both hands",
            both(),
            vec![I(MAIN), U(MAIN), I(OFF), U(OFF)],
            vec![
                on(MAIN),
                Seen::Entity(MAIN, OPEN),
                off(MAIN),
                Seen::Item(MAIN, OPEN),
                on(OFF),
                Seen::Entity(OFF, OPEN),
                off(OFF),
                Seen::Item(OFF, OPEN),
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
    scene.plan(Plan::Claim(MAIN));
    let next = [scene.check(OFF, false), Seen::Item(OFF, OPEN)];
    let on_block = Seen::Check {
        hand: MAIN,
        target: Some(Clicked::Block(BLOCK)),
        held: false,
    };
    let on_entity = scene.check(MAIN, true);
    for (packets, expected) in [
        (
            [I(MAIN), U(MAIN), I(OFF), U(OFF), TickEnd, U(OFF)],
            [
                on_entity,
                Seen::Entity(MAIN, CLAIMED),
                Seen::Item(MAIN, CLAIMED),
                Seen::Entity(OFF, CLAIMED),
                Seen::Item(OFF, CLAIMED),
            ],
        ),
        (
            [B(MAIN), U(MAIN), B(OFF), U(OFF), TickEnd, U(OFF)],
            [
                on_block,
                Seen::Block(MAIN, CLAIMED),
                Seen::Item(MAIN, CLAIMED),
                Seen::Block(OFF, CLAIMED),
                Seen::Item(OFF, CLAIMED),
            ],
        ),
    ] {
        scene.send(&packets);
        let expected: Vec<Seen> = expected.into_iter().chain(next).collect();
        assert_eq!(scene.seen(), expected, "{packets:?}");
    }
}

fn corrections(out: &[Out], session: PlayerSession) -> Vec<String> {
    out.iter()
        .filter_map(|out| match out {
            Out::Packet(packet)
                if matches!(packet.target, PacketTarget::SinglePlayer(to) if to == session) =>
            {
                Some(&packet.data)
            }
            _ => None,
        })
        .filter_map(|packet| match packet {
            PacketPayload::ContainerSetSlot(slot) => Some(format!("slot {}", slot.slot)),
            packet => own_body::<ClientboundSetEntityData>(packet)
                .and_then(living_flags)
                .map(|flags| format!("flags {flags}")),
        })
        .collect()
}

fn living_flags(mut body: &[u8]) -> Option<i8> {
    let data = ClientboundSetEntityData::decode(&mut body).unwrap();
    data.metadata.0.iter().find_map(|entry| match entry {
        MetadataEntry {
            index: 8,
            value: MetaDataValue::Byte(flags),
        } => Some(*flags),
        _ => None,
    })
}

#[test]
fn itu_evt_005_a_use_that_the_server_stops_sends_the_slot_and_the_living_flags_again() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), Some(STONE));
    let session = scene.server.session_of(scene.alice).unwrap();
    let _ = scene.outputs();
    let main = vec!["flags 0", "slot 36"];
    let off = vec!["flags 0", "slot 45"];
    let rows = [
        ("open", Plan::Watch, vec![U(MAIN)], vec![]),
        ("claimed", Plan::Claim(MAIN), vec![U(MAIN)], main.clone()),
        ("claimed off", Plan::Claim(OFF), vec![B(OFF)], off),
        ("claimed on a block", Plan::Claim(MAIN), vec![B(MAIN)], main),
        ("started", Plan::Start(MAIN), vec![U(MAIN)], vec!["flags 1"]),
        (
            "released",
            Plan::Watch,
            vec![Action(PlayerAction::ReleaseUseItem)],
            vec!["flags 0"],
        ),
        (
            "started off",
            Plan::Start(OFF),
            vec![U(OFF)],
            vec!["flags 3"],
        ),
    ];
    for (name, plan, packets, expected) in rows {
        scene.plan(plan);
        scene.send(&[TickEnd]);
        scene.send(&packets);
        assert_eq!(corrections(&scene.outputs(), session), expected, "{name}");
    }
    scene.send(&[Action(PlayerAction::CancelUseItem)]);
    let _ = scene.outputs();
    scene.plan(Plan::Watch);
    start_cooldown(scene.server.world(), scene.player, 100);
    scene.send(&[U(MAIN)]);
    assert_eq!(
        corrections(&scene.outputs(), session),
        ["flags 0", "slot 36"],
        "refused"
    );
}

#[test]
fn itu_lst_003_a_viewer_sees_the_hand_of_a_lasting_use() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), Some(STICK));
    let id = player_network_id(scene.server.session_of(scene.alice).unwrap());
    let bob = scene.server.session_of(scene.bob).unwrap();
    for (plan, packet, flags) in [
        (Plan::Start(MAIN), U(MAIN), 1),
        (Plan::Watch, Action(PlayerAction::ReleaseUseItem), 0),
        (Plan::Start(OFF), U(OFF), 3),
        (Plan::Watch, Action(PlayerAction::CancelUseItem), 0),
    ] {
        scene.plan(plan);
        scene.send(&[packet, TickEnd]);
        let packets = sent_to(bob, scene.server.ticks_all(3));
        let seen: Vec<i8> = replicated(&packets)
            .iter()
            .filter(|(packet, _)| *packet == ClientboundSetEntityData::ID)
            .filter(|(_, body)| {
                ClientboundSetEntityData::decode(&mut body.as_slice())
                    .is_ok_and(|data| data.entity_id.0 == id)
            })
            .filter_map(|(_, body)| living_flags(body))
            .collect();
        assert_eq!(seen, [flags], "{packet:?}");
    }
}

#[derive(Clone, Copy, Debug)]
enum End {
    Send(&'static [Sent]),
    Replace,
    Spend,
    Finish,
    Watch,
    WatchAndRelease,
    Forget,
    DropSlots,
    Die,
    Leave,
    ChangeDimension,
}

#[test]
fn itu_lst_002_each_end_of_a_lasting_use_gives_one_release_or_one_cancel() {
    use PlayerAction::{CancelUseItem, ReleaseUseItem, SwapItemWithOffhand};
    let released = |ticks| Some(Seen::Released(MAIN, ticks));
    let cancelled = |ticks| Some(Seen::Cancelled(MAIN, ticks));
    let mut scene = Scene::start();
    for (end, expected) in [
        (End::Send(&[]), None),
        (End::Send(&[Action(ReleaseUseItem)]), released(5)),
        (End::Send(&[Action(CancelUseItem)]), cancelled(5)),
        (End::Send(&[Action(SwapItemWithOffhand)]), cancelled(5)),
        (
            End::Send(&[
                Action(SwapItemWithOffhand),
                Action(SwapItemWithOffhand),
                Action(ReleaseUseItem),
            ]),
            cancelled(5),
        ),
        (End::Send(&[Select(3)]), cancelled(5)),
        (
            End::Send(&[Select(3), Action(ReleaseUseItem)]),
            cancelled(5),
        ),
        (End::Replace, cancelled(5)),
        (End::Spend, None),
        (End::Finish, None),
        (End::Watch, cancelled(5)),
        (End::WatchAndRelease, cancelled(5)),
        (End::Forget, cancelled(4)),
        (End::DropSlots, cancelled(5)),
        (End::Die, cancelled(5)),
        (End::Leave, cancelled(5)),
        (End::ChangeDimension, cancelled(5)),
    ] {
        if !matches!(end, End::Send(_) | End::Replace | End::Spend | End::Finish) {
            scene = Scene::start();
        }
        scene.server.set_game_mode(scene.player, GameMode::Survival);
        scene.hold(Some(FIVE_STICKS), None);
        scene.plan(Plan::Start(MAIN));
        scene.send(&[Select(0), TickEnd, U(MAIN)]);
        let _ = scene.server.ticks_all(1);
        let expected_start = vec![scene.check(MAIN, false), Seen::Item(MAIN, CLAIMED)];
        assert_eq!(scene.take_seen(), expected_start, "{end:?}");
        let _ = scene.server.ticks_all(4);
        scene.end(end);
        let _ = scene.server.ticks_all(3);
        let expected: Vec<Seen> = expected.into_iter().collect();
        assert_eq!(scene.take_seen(), expected, "{end:?}");
        if scene.server.world().get_entity(scene.player).is_ok() {
            scene.send(&[Action(CancelUseItem), Action(ReleaseUseItem)]);
            let _ = scene.server.ticks_all(1);
            let left = scene.take_seen();
            let lasts = matches!(end, End::Send([]) | End::Spend);
            assert_eq!(left.len(), usize::from(lasts), "{end:?}: {left:?}");
        }
    }
}

#[test]
fn itu_lst_001_a_new_lasting_use_cancels_the_last_one_and_an_empty_hand_starts_none() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
    scene.plan(Plan::Start(MAIN));
    scene.send(&[U(MAIN), TickEnd]);
    let _ = scene.server.ticks_all(3);
    let start = [scene.check(MAIN, false), Seen::Item(MAIN, CLAIMED)];
    assert_eq!(scene.take_seen(), start);
    scene.send(&[U(MAIN), TickEnd]);
    let _ = scene.server.ticks_all(1);
    assert_eq!(
        scene.take_seen(),
        [
            scene.check(MAIN, false),
            Seen::Cancelled(MAIN, 3),
            Seen::Item(MAIN, CLAIMED),
        ]
    );
    scene.hold(None, None);
    let _ = scene.server.ticks_all(1);
    let _ = scene.take_seen();
    scene.send(&[I(MAIN), Action(PlayerAction::ReleaseUseItem)]);
    let _ = scene.server.ticks_all(1);
    assert_eq!(
        scene.take_seen(),
        [scene.check(MAIN, true), Seen::Entity(MAIN, CLAIMED)]
    );
}

#[test]
fn itu_lst_001_a_player_that_cannot_use_an_item_starts_no_lasting_use() {
    for (name, prepare) in [
        (
            "an empty hand",
            (|scene| scene.hold(None, None)) as fn(&mut Scene),
        ),
        ("a spectator", |scene| {
            scene
                .server
                .set_game_mode(scene.player, GameMode::Spectator);
        }),
        ("a client that loads the level", |scene| {
            let world = scene.server.world();
            world
                .entity_mut(scene.player)
                .insert(UnloadedClient::default());
        }),
        ("a dead player", |scene| {
            host_app::set_health(scene.server.world(), scene.player, 0.0);
            let _ = scene.server.ticks_all(1);
        }),
    ] {
        let mut scene = Scene::start();
        scene.hold(Some(STICK), None);
        prepare(&mut scene);
        let world = scene.server.world();
        world.commands().entity(scene.player).start_item_use(MAIN);
        world.flush();
        let active = world.get::<ActiveUse>(scene.player).unwrap();
        assert_eq!(active.get(), None, "{name}");
    }
}

#[test]
fn itu_evt_005_a_claimed_use_that_does_not_outlive_its_tick_corrects_the_client() {
    for plan in [
        Plan::SpendAndStart,
        Plan::StartAndSpend,
        Plan::StartAndFinish,
        Plan::StartAndWatch,
    ] {
        let mut scene = Scene::start();
        scene.hold(Some(STICK), None);
        let session = scene.server.session_of(scene.alice).unwrap();
        let _ = scene.outputs();
        scene.plan(plan);
        scene.send(&[U(MAIN)]);
        let sent = corrections(&scene.outputs(), session);
        assert_eq!(sent, ["flags 0", "slot 36"], "{plan:?}");
    }
}

#[test]
fn itu_cdn_001_a_new_life_has_no_cooldown_and_no_claimed_click() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), Some(STICK));
    start_cooldown(scene.server.world(), scene.player, 1000);
    scene.plan(Plan::Claim(MAIN));
    scene.send(&[B(MAIN)]);
    let _ = scene.server.ticks_all(1);
    host_app::set_health(scene.server.world(), scene.player, 0.0);
    let _ = scene.server.ticks_all(2);
    let dimension = scene.server.dim;
    let world = scene.server.world();
    let request = RespawnRequest {
        player: scene.player,
        dimension,
        transform: *world.get::<Transform>(scene.player).unwrap(),
    };
    world.write_message(request);
    let _ = scene.server.ticks_all(6);
    assert_eq!(scene.server.player(scene.alice), scene.player);
    assert!(
        !scene
            .server
            .world()
            .entity(scene.player)
            .contains::<Dying>()
    );
    scene.server.queue(scene.alice, &ServerboundPlayerLoaded);
    scene.hold(Some(STICK), Some(STICK));
    let _ = scene.take_seen();
    scene.plan(Plan::Watch);
    scene.send(&[U(OFF)]);
    assert_eq!(
        scene.seen(),
        [scene.check(OFF, false), Seen::Item(OFF, OPEN)]
    );
}

#[test]
fn itu_cdn_001_a_player_without_a_cooldown_uses_the_item() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
    start_cooldown(scene.server.world(), scene.player, 1000);
    start_cooldown(scene.server.world(), scene.player, 0);
    let world = scene.server.world();
    let cooldowns = world.get::<ItemCooldowns>(scene.player);
    assert_eq!(cooldowns, Some(&ItemCooldowns::default()));
    world.entity_mut(scene.player).remove::<ItemCooldowns>();
    scene.send(&[U(MAIN)]);
    assert_eq!(
        scene.seen(),
        [scene.check(MAIN, false), Seen::Item(MAIN, OPEN)]
    );
}

#[test]
fn itu_ref_002_only_the_block_step_is_open_to_a_spectator_and_with_a_cooldown() {
    use UseItemRefusal::{Cooldown, Spectator};
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
    for (mode, reason) in [
        (GameMode::Spectator, Spectator),
        (GameMode::Survival, Cooldown),
    ] {
        scene.server.set_game_mode(scene.player, mode);
        if reason == Cooldown {
            start_cooldown(scene.server.world(), scene.player, 100);
        }
        let _ = scene.server.ticks_all(1);
        scene.send(&[I(MAIN), TickEnd, B(MAIN), U(MAIN)]);
        let refused = UseItemState::Refused(reason);
        assert_eq!(
            scene.seen(),
            [
                Seen::Entity(MAIN, refused),
                scene.check_block(MAIN),
                Seen::Block(MAIN, OPEN),
                Seen::Item(MAIN, refused),
            ],
            "{reason:?}"
        );
    }
}

#[test]
fn itu_ref_007_and_008_an_open_teleport_and_the_height_limits_refuse_a_block() {
    let refused = |reason| UseItemState::Refused(reason);
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
    let top = DVec3::new(8.5, 319.0, 8.5);
    let world = scene.server.world();
    world
        .get_mut::<Transform>(scene.player)
        .unwrap()
        .translation = top;
    let _ = scene.server.ticks_all(2);
    let highest = BlockPos::new(8, 319, 9);
    let near = scene.place_interaction(9, DVec3::new(0.0, 0.0, 2.0), 1.0);
    scene.use_item_on(MAIN, highest);
    scene.send(&[U(MAIN), TickEnd]);
    scene.interact(near, MAIN, DVec3::ZERO);
    let entity = Seen::Check {
        hand: MAIN,
        target: Some(Clicked::Entity(near)),
        held: false,
    };
    assert_eq!(
        scene.seen(),
        [
            Seen::Block(MAIN, refused(UseItemRefusal::Teleport)),
            scene.check(MAIN, false),
            Seen::Item(MAIN, OPEN),
            entity,
            Seen::Entity(MAIN, OPEN),
        ],
        "an open teleport stops only the step of the block"
    );
    scene.accept_teleport();
    scene.use_item_on(MAIN, highest.offset(0, 1, 0));
    scene.send(&[TickEnd]);
    scene.use_item_on(MAIN, highest);
    assert_eq!(
        scene.seen(),
        [
            Seen::Block(MAIN, refused(UseItemRefusal::Height)),
            Seen::Check {
                hand: MAIN,
                target: Some(Clicked::Block(highest)),
                held: false,
            },
            Seen::Block(MAIN, OPEN),
        ]
    );
}

#[test]
fn itu_clk_005_a_click_above_the_limit_of_a_server_tick_gives_no_check_event() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
    for _ in 0..2 {
        for _ in 0..200 {
            scene.send(&[U(MAIN)]);
        }
        let _ = scene.server.ticks_all(1);
        let seen = scene.take_seen();
        let checks = seen
            .iter()
            .filter(|seen| matches!(seen, Seen::Check { .. }))
            .count();
        let refused = Seen::Item(MAIN, UseItemState::Refused(UseItemRefusal::Rate));
        let over = seen.iter().filter(|&&seen| seen == refused).count();
        assert_eq!((checks, over), (20, 180));
    }
}

#[test]
fn itu_evt_005_the_refused_steps_of_a_tick_share_one_correction() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
    let session = scene.server.session_of(scene.alice).unwrap();
    let _ = scene.outputs();
    scene.send(&[U(MAIN); 60]);
    let out = scene.outputs();
    assert_eq!(corrections(&out, session), ["flags 0", "slot 36"]);
}

#[test]
fn itu_evt_002_a_cooldown_that_the_claim_starts_does_not_refuse_the_rest_of_the_click() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
    scene.plan(Plan::ClaimAndCool);
    scene.send(&[I(MAIN), U(MAIN), TickEnd, U(MAIN)]);
    assert_eq!(
        scene.seen(),
        [
            scene.check(MAIN, true),
            Seen::Entity(MAIN, CLAIMED),
            Seen::Item(MAIN, CLAIMED),
            Seen::Item(MAIN, UseItemState::Refused(UseItemRefusal::Cooldown)),
        ]
    );
}

#[test]
fn itu_clk_002_a_use_item_on_starts_a_click() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
    scene.send(&[B(MAIN), TickEnd, TickEnd, TickEnd, TickEnd, B(MAIN)]);
    let held = |held| Seen::Check {
        hand: MAIN,
        target: Some(Clicked::Block(BLOCK)),
        held,
    };
    let open = Seen::Block(MAIN, OPEN);
    assert_eq!(scene.seen(), [held(false), open, held(true), open]);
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
            target: Some(Clicked::Entity(target)),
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
        (
            "an item that names the group of the other item",
            STICK_OF_STONE,
            STONE,
            0,
            refused,
        ),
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
fn itu_ref_001_a_dead_player_or_a_client_that_has_not_loaded_the_level_uses_nothing() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), Some(STICK));
    let (carol, _) = scene.server.join(Uuid::from_u128(333), "Carol");
    let _ = scene.server.ticks_all(2);
    let carol_player = scene.server.player(carol);
    host_app::set_health(scene.server.world(), scene.player, 0.0);
    let _ = scene.outputs();
    let alice = scene.alice;
    for (name, anchor) in [("dead", alice), ("not loaded", carol)] {
        scene.alice = anchor;
        scene.send(&[I(MAIN), U(MAIN), B(MAIN)]);
        let out = scene.outputs();
        assert_eq!(scene.take_seen(), [], "{name}");
        assert!(!out.iter().any(|out| matches!(out, Out::Ack(_))), "{name}");
    }
    let world = scene.server.world();
    assert!(world.get::<Dying>(carol_player).is_none(), "Carol is alive");
    scene.server.queue(carol, &ServerboundPlayerLoaded);
    scene.accept_teleport();
    scene.send(&[I(MAIN)]);
    assert_eq!(
        scene.seen(),
        [scene.check(MAIN, true), Seen::Entity(MAIN, OPEN)]
    );
}

#[test]
fn itu_ref_005_the_use_of_an_empty_hand_gives_no_check_event_and_one_acknowledgement() {
    let mut scene = Scene::start();
    let _ = scene.outputs();
    scene.send(&[U(MAIN)]);
    let session = scene.server.session_of(scene.alice).unwrap();
    let out = scene.outputs();
    assert_eq!(scene.take_seen(), [Seen::Item(MAIN, EMPTY)]);
    assert_eq!(corrections(&out, session), [] as [String; 0]);
    let acks = out.iter().filter(|out| matches!(out, Out::Ack(_))).count();
    assert_eq!(acks, 1);
}

#[test]
fn itu_ref_002_a_negative_sequence_disconnects_with_no_check_event() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
    let _ = scene.outputs();
    scene.use_item(MAIN, -1, Look::default());
    let out = scene.outputs();
    let refused = UseItemState::Refused(UseItemRefusal::Sequence);
    assert_eq!(scene.take_seen(), [Seen::Item(MAIN, refused)]);
    assert!(out.iter().any(|out| matches!(
        out,
        Out::Packet(packet) if matches!(packet.data, PacketPayload::Disconnect { .. })
    )));
}

#[test]
fn itu_evt_001_the_check_event_has_the_point_and_the_look() {
    let mut scene = Scene::start();
    scene.hold(Some(STICK), None);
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
