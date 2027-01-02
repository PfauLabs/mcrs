use crate::support::{Pose, pose, set_game_mode, test_item_table};
use bevy_app::{App, FixedUpdate, Last};
use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_dimension_job_fixtures::TickEndJobs;
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_damage::{DamageSet, PendingHits};
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, GameRules};
use mcrs_minecraft_engine_entity_motion::Kinematics;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_health::HitRecord;
use mcrs_minecraft_engine_host::{BirthClockPlugin, WorldClockHostPlugin};
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_player_state::{LastMove, PlayerFood, player_network_id};
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_value::PlayerSprinting;
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_motion_state::{BodyState, FallDistance, OnGround, Transform};
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundSetEntityMotion,
};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    PlayerCommandAction, ServerboundAttack, ServerboundChatCommand, ServerboundPlayerCommand,
    ServerboundPlayerLoaded,
};
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_server::{
    VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin,
    VanillaPlayerAttackPlugin,
};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;
use mcrs_minecraft_wire::{Bounded, VarInt};

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, HealthView, PlayServer, decoded, own_decoded, sent_to};
use crate::mob::mob_replication::mobs_in;
use crate::mob::pig_watch::{PigWatch, add_pig_watch};

const ALICE: Uuid = Uuid::from_u128(111);
const BOB: Uuid = Uuid::from_u128(222);
const DEFAULT_KNOCKBACK: f64 = 0.4000000059604645;

#[derive(Component)]
struct Cancelled;

fn body_state(world: &World, entity: Entity) -> BodyState {
    let entity = world.entity(entity);
    (entity.get_components::<Kinematics>())
        .expect("a body")
        .state()
}

fn cancel_hits(mut pending: ResMut<PendingHits>, cancelled: Query<(), With<Cancelled>>) {
    pending.retain(|request| !cancelled.contains(request.target.entity));
}

fn cancel_plugin(app: &mut App) {
    app.add_systems(FixedUpdate, cancel_hits.in_set(DamageSet::PacketFilter));
}

#[derive(Resource, Default)]
struct Captured(Vec<OutboundPlayerPacket>);

fn capture(mut packets: MessageReader<OutboundPlayerPacket>, mut captured: ResMut<Captured>) {
    captured.0.extend(packets.read().cloned());
}

fn capture_plugin(app: &mut App) {
    app.init_resource::<Captured>();
    app.add_systems(Last, capture.before(TickEndJobs));
}

fn take_disconnected(world: &mut World, session: PlayerSession) -> bool {
    std::mem::take(&mut world.resource_mut::<Captured>().0)
        .iter()
        .any(|packet| {
            matches!(
                (&packet.target, &packet.data),
                (PacketTarget::SinglePlayer(target), PacketPayload::Disconnect { .. })
                    if *target == session
            )
        })
}

fn health(world: &World, entity: Entity) -> f32 {
    host_app::health_view(world, entity).unwrap().health.health
}

fn translation(world: &World, entity: Entity) -> DVec3 {
    world.get::<Transform>(entity).unwrap().translation
}

fn place(world: &mut World, entity: Entity, at: DVec3) {
    world.get_mut::<Transform>(entity).unwrap().translation = at;
}

fn ground(world: &mut World, entity: Entity, on_ground: bool) {
    world.get_mut::<OnGround>(entity).unwrap().0 = on_ground;
}

fn exhaustion(world: &World, entity: Entity) -> f32 {
    world.get::<PlayerFood>(entity).unwrap().exhaustion
}

fn last_move_sq(world: &World, entity: Entity) -> f64 {
    world
        .get::<LastMove>(entity)
        .unwrap()
        .horizontal_distance_sq()
}

fn last_hit_tick(world: &World, entity: Entity) -> Option<u64> {
    (world.get::<HitRecord>(entity))
        .and_then(|record| record.state().last())
        .map(|hit| hit.tick)
}

struct Arena {
    server: PlayServer,
    alice: Entity,
    bob: Entity,
    alice_player: Entity,
    bob_player: Entity,
    alice_pose: Pose,
}

impl Arena {
    fn start() -> Self {
        Self::start_with(|_| {})
    }

    fn start_with(add_plugins: fn(&mut App)) -> Self {
        Self::start_in(
            &[("minecraft:overworld", "minecraft:overworld")],
            add_plugins,
        )
    }

    fn start_in(dimensions: &[(&str, &str)], add_plugins: fn(&mut App)) -> Self {
        let mut app = host_app::make_host_app();
        app.add_plugins(BirthClockPlugin);
        app.add_plugins(CommandPlugin::<VanillaCommands>::new());
        app.add_plugins(VanillaCommandsPlugin);
        app.add_plugins((
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaPlayerAttackPlugin,
        ));
        add_plugins(&mut app);
        app.add_dimension_plugin(cancel_plugin);
        app.add_dimension_plugin(capture_plugin);
        let mut server = PlayServer::start_in(app, dimensions, &[(ALICE, 2)], 0);
        queue_stone_column(&server, 0, 0);
        let (alice, _) = server.join(ALICE, "Alice");
        let (bob, _) = server.join(BOB, "Bob");
        server.queue(alice, &ServerboundPlayerLoaded);
        server.queue(bob, &ServerboundPlayerLoaded);
        let sessions = [alice, bob].map(|anchor| server.session_of(anchor).unwrap());
        let (_, (alice_player, bob_player, alice_pose)) = server.ticks_all_to(2, move |world| {
            let [alice_player, bob_player] =
                sessions.map(|session| host_app::player_of(world, session).unwrap());
            place(world, bob_player, DVec3::new(8.5, 64.0, 10.5));
            (alice_player, bob_player, pose(world, alice_player))
        });
        Self {
            server,
            alice,
            bob,
            alice_player,
            bob_player,
            alice_pose,
        }
    }

    fn summon_pig(&mut self, at: DVec3, summoned: Summoned) -> (Entity, i32) {
        let data = match summoned {
            Summoned::NoAiOnGround => "NoAI:1b,OnGround:1b",
            Summoned::NoAi => "NoAI:1b",
            Summoned::Ai => "",
        };
        let command = format!("summon minecraft:pig {} {} {} {{{data}}}", at.x, at.y, at.z);
        self.server.queue(
            self.alice,
            &ServerboundChatCommand {
                command: Bounded(&command),
            },
        );
        let (_, mut mobs) = self.server.ticks_all_to(10, mobs_in);
        let pig = mobs.pop().expect("the summon makes a pig");
        (pig.entity, wire_id(pig.id).0)
    }

    fn target(&mut self, target: Target, near: DVec3) -> (Entity, i32) {
        match target {
            Target::Bob { pvp, .. } => {
                self.server.at_tick_start(move |world| {
                    world
                        .resource_mut::<GameRules>()
                        .set(GameRule::Pvp, i32::from(pvp));
                });
                let session = self.server.session_of(self.bob).unwrap();
                (self.bob_player, player_network_id(session))
            }
            Target::Herself => {
                let session = self.server.session_of(self.alice).unwrap();
                (self.alice_player, player_network_id(session))
            }
            Target::Pig(summoned) => self.summon_pig(near, summoned),
            Target::DyingPig => {
                let pig = self.summon_pig(near, Summoned::NoAi);
                self.server
                    .at_tick_start(move |world| host_app::set_health(world, pig.0, 1.0));
                pig
            }
            Target::FarPig => self.summon_pig(DVec3::new(14.5, 64.0, 15.5), Summoned::NoAi),
            Target::CancelledPig => {
                let pig = self.summon_pig(near, Summoned::NoAi);
                self.server.at_tick_start(move |world| {
                    world.entity_mut(pig.0).insert(Cancelled);
                });
                pig
            }
            Target::UnknownId => (self.summon_pig(near, Summoned::NoAi).0, i32::MAX),
        }
    }

    fn move_alice(&mut self, from: Entity, to: Entity, key: &'static str) {
        let session = self.server.session_of(self.alice).unwrap();
        self.server.at_tick_start_in(from, move |world| {
            let player = host_app::player_of(world, session).unwrap();
            let transform = *world.get::<Transform>(player).unwrap();
            host_app::travel(world, player, key, transform);
        });
        let (_, player) = self
            .server
            .ticks_all_to_in(to, 3, move |world| host_app::player_of(world, session));
        self.alice_player = player.unwrap();
    }

    fn attack<R: Send + 'static>(
        &mut self,
        target: Entity,
        id: i32,
        read: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> (Attack, R) {
        self.server.queue(
            self.alice,
            &ServerboundAttack {
                entity_id: VarInt(id),
            },
        );
        let alice = self.server.session_of(self.alice).unwrap();
        let session = self.server.session_of(self.bob).unwrap();
        let view = move |world: &mut World| host_app::health_view(world, target).unwrap();
        let before = self.server.at_tick_start(view);
        let mut packets = Vec::new();
        let mut views = Vec::new();
        for _ in 0..2 {
            let (sent, now) = self.server.ticks_all_to(1, view);
            packets.extend(sent);
            views.push(now);
        }
        let (sent, (now, disconnected, answer)) = self.server.ticks_all_to(1, move |world| {
            (view(world), take_disconnected(world, alice), read(world))
        });
        packets.extend(sent);
        views.push(now);
        let before = before.take().unwrap();
        let after_hit = views
            .into_iter()
            .find(|now| now.health.health != before.health.health);
        let attack = Attack {
            seen: sent_to(session, packets),
            after_hit,
            disconnected,
        };
        (attack, answer)
    }

    fn start_sprint(&mut self) {
        let session = self.server.session_of(self.alice).unwrap();
        self.server.queue(
            self.alice,
            &ServerboundPlayerCommand {
                entity_id: VarInt(player_network_id(session)),
                action: PlayerCommandAction::StartSprinting,
                data: VarInt(0),
            },
        );
    }

    fn forget_disconnects(&mut self) {
        let session = self.server.session_of(self.alice).unwrap();
        self.server
            .at_tick_start(move |world| take_disconnected(world, session));
    }
}

struct Attack {
    seen: Vec<PacketPayload>,
    after_hit: Option<HealthView>,
    disconnected: bool,
}

fn assert_pushed_away(
    alice: DVec3,
    name: &str,
    id: i32,
    at: DVec3,
    summoned: Summoned,
    seen: &[PacketPayload],
) {
    let pushed = decoded::<ClientboundSetEntityMotion>(seen)
        .into_iter()
        .find(|motion| motion.entity_id.0 == id)
        .expect("the viewer sees the knockback of the pig")
        .velocity
        .0;
    let away = (at - alice).with_y(0.0).normalize();
    let (horizontal, lift) = match summoned {
        Summoned::NoAiOnGround => (DEFAULT_KNOCKBACK, 0.4),
        Summoned::NoAi => (DEFAULT_KNOCKBACK, 0.0),
        Summoned::Ai => (0.2184000286221508, 0.2751840104494096),
    };
    let expected = away * horizontal + DVec3::Y * lift;
    assert!(
        pushed.abs_diff_eq(expected, 1.0E-4),
        "{name}: ATK-KB-005 sends the velocity directly after the knockback: {pushed} != {expected}"
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gait {
    Walk,
    Sprint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Summoned {
    NoAiOnGround,
    NoAi,
    Ai,
}

#[derive(Clone, Copy, Debug)]
enum Target {
    Bob { pvp: bool, gait: Gait },
    Herself,
    Pig(Summoned),
    DyingPig,
    FarPig,
    CancelledPig,
    UnknownId,
}

struct Case {
    name: &'static str,
    attacker: GameMode,
    target: Target,
    lost: f32,
    ends: Ends,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ends {
    Unchecked,
    Hurt,
    Dying,
}

const CASES: [Case; 12] = [
    Case {
        name: "a pig with NoAI and OnGround hit by an empty hand at full strength",
        attacker: GameMode::Survival,
        target: Target::Pig(Summoned::NoAiOnGround),
        lost: 1.0,
        ends: Ends::Hurt,
    },
    Case {
        name: "a pig with AI at rest hit by an empty hand at full strength",
        attacker: GameMode::Survival,
        target: Target::Pig(Summoned::Ai),
        lost: 1.0,
        ends: Ends::Hurt,
    },
    Case {
        name: "a pig with NoAI and no OnGround hit by an empty hand at full strength",
        attacker: GameMode::Survival,
        target: Target::Pig(Summoned::NoAi),
        lost: 1.0,
        ends: Ends::Hurt,
    },
    Case {
        name: "a pig with one health point killed by an empty hand",
        attacker: GameMode::Survival,
        target: Target::DyingPig,
        lost: 1.0,
        ends: Ends::Dying,
    },
    Case {
        name: "a player with pvp off",
        attacker: GameMode::Survival,
        target: Target::Bob {
            pvp: false,
            gait: Gait::Walk,
        },
        lost: 0.0,
        ends: Ends::Unchecked,
    },
    Case {
        name: "a player with pvp on",
        attacker: GameMode::Survival,
        target: Target::Bob {
            pvp: true,
            gait: Gait::Walk,
        },
        lost: 1.0,
        ends: Ends::Unchecked,
    },
    Case {
        name: "a player with pvp on hit by a sprint attack",
        attacker: GameMode::Survival,
        target: Target::Bob {
            pvp: true,
            gait: Gait::Sprint,
        },
        lost: 1.0,
        ends: Ends::Unchecked,
    },
    Case {
        name: "a pig hit by a spectator",
        attacker: GameMode::Spectator,
        target: Target::Pig(Summoned::NoAi),
        lost: 0.0,
        ends: Ends::Unchecked,
    },
    Case {
        name: "a pig out of reach",
        attacker: GameMode::Survival,
        target: Target::FarPig,
        lost: 0.0,
        ends: Ends::Unchecked,
    },
    Case {
        name: "a pig whose hit a filter cancels",
        attacker: GameMode::Survival,
        target: Target::CancelledPig,
        lost: 0.0,
        ends: Ends::Unchecked,
    },
    Case {
        name: "the attacker herself",
        attacker: GameMode::Survival,
        target: Target::Herself,
        lost: 0.0,
        ends: Ends::Unchecked,
    },
    Case {
        name: "an id that names no entity",
        attacker: GameMode::Survival,
        target: Target::UnknownId,
        lost: 0.0,
        ends: Ends::Unchecked,
    },
];

fn assert_ends(case: &Case, after_hit: Option<HealthView>) {
    match case.ends {
        Ends::Unchecked => {}
        Ends::Hurt => {
            let changed = after_hit.expect("the hit changes the health");
            assert_eq!(
                (changed.timers.hurt_time, changed.timers.damage_cooldown),
                (9, 19),
                "{}: ATK-ORD-005 counts the hit down in its tick",
                case.name
            );
        }
        Ends::Dying => {
            let changed = after_hit.expect("the hit changes the health");
            assert_eq!(
                changed.death_time,
                Some(1),
                "{}: ATK-ORD-005 counts the death in its tick",
                case.name
            );
        }
    }
}

#[test]
fn atk_str_002_a_new_player_starts_with_an_attack_counter_of_0() {
    let mut app = host_app::make_host_app();
    app.add_plugins(BirthClockPlugin);
    app.add_plugins(VanillaPlayerAttackPlugin);
    let mut server = PlayServer::start(app, &[], 0);
    let _ = server.ticks_all(20);
    let before = server.app.world().resource::<BirthClock>().0;
    let (_, _, (after, counter)) = server.join_to(ALICE, "Alice", |world, player| {
        (
            world.resource::<BirthClock>().0,
            *world.get::<AttackCounter>(player).unwrap(),
        )
    });
    assert!(before > 0, "the clock runs before the join");
    assert!(
        (before..=after).contains(&counter.reset_at),
        "the counter starts at 0 in the tick of the join, not at the start of the clock: {} outside {before}..={after}",
        counter.reset_at
    );
}

#[derive(Clone, Copy, Debug)]
enum HitWriter {
    Attack,
    Command,
}

#[test]
fn a_hit_records_its_tick_and_knocks_back() {
    goal_pnc_001_a_hit_before_the_tick_records_the_game_time_of_the_last_tick();
    a_hit_on_another_pig_between_two_hits_keeps_the_composed_knockback();
    a_knockback_in_a_frozen_tick_moves_the_velocity_and_reaches_the_viewers();
    a_pig_with_a_full_knockback_resistance_from_an_edit_keeps_its_velocity();
    atk_ord_005_ai_mob_sees_hit_record_and_knockback_in_the_same_tick();
}

fn goal_pnc_001_a_hit_before_the_tick_records_the_game_time_of_the_last_tick() {
    const GAME_TIME: i64 = 5_000_000_000;
    for (writer, frozen, recorded) in [
        (HitWriter::Attack, false, 4_999_999_999),
        (HitWriter::Command, false, 4_999_999_999),
        (HitWriter::Attack, true, 5_000_000_000),
    ] {
        let mut arena = Arena::start();
        set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
        let (pig, id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
        arena.server.app.insert_resource(GameTime(GAME_TIME));
        if frozen {
            arena.server.freeze();
        }
        let _ = arena.server.ticks_all(2);
        match writer {
            HitWriter::Attack => arena.server.queue(
                arena.alice,
                &ServerboundAttack {
                    entity_id: VarInt(id),
                },
            ),
            HitWriter::Command => arena.server.queue(
                arena.alice,
                &ServerboundChatCommand {
                    command: Bounded("damage @e[type=minecraft:pig,limit=1] 1 minecraft:cactus"),
                },
            ),
        }
        let (_, last) = arena
            .server
            .ticks_all_to(3, move |world| last_hit_tick(world, pig));
        assert_eq!(
            last,
            Some(recorded),
            "{writer:?}, frozen {frozen}: a hit before the tick of the dimension gets the game time \
             of the last tick"
        );
    }
}

#[test]
fn the_server_decides_which_attack_hits() {
    the_server_accepts_or_refuses_an_attack();
    the_attack_packet_that_arrives_first_hits_first();
}

fn the_server_accepts_or_refuses_an_attack() {
    let mut arena = Arena::start();
    set_game_mode(&arena.server, arena.bob_player, GameMode::Survival);
    let mut walk_push = None;
    for (index, case) in CASES.iter().enumerate() {
        set_game_mode(&arena.server, arena.alice_player, case.attacker);
        let near = DVec3::new(5.5 + index as f64, 64.0, 10.5);
        let (target, id) = arena.target(case.target, near);
        let (_, before) = arena
            .server
            .ticks_all_to(10, move |world| health(world, target));

        if let Target::Bob {
            gait: Gait::Sprint, ..
        } = case.target
        {
            arena.start_sprint();
        }
        arena.forget_disconnects();
        let alice_player = arena.alice_player;
        let (
            Attack {
                seen: to_bob,
                after_hit,
                disconnected,
            },
            (after, alice_at, sprinting),
        ) = arena.attack(target, id, move |world| {
            (
                health(world, target),
                translation(world, alice_player),
                world.get::<PlayerSprinting>(alice_player).unwrap().0,
            )
        });
        let hurt = decoded::<ClientboundDamageEvent>(&to_bob).len();

        assert_eq!(before - after, case.lost, "{}", case.name);
        assert_eq!(hurt, usize::from(case.lost > 0.0), "{}", case.name);
        assert_eq!(
            disconnected,
            matches!(case.target, Target::Herself),
            "{}",
            case.name
        );
        assert_ends(case, after_hit);
        if let Target::Pig(summoned) = case.target
            && case.lost > 0.0
        {
            assert_pushed_away(alice_at, case.name, id, near, summoned, &to_bob);
        }
        if let Target::Bob { pvp: true, gait } = case.target {
            let pushed = own_decoded::<ClientboundSetEntityMotion>(&to_bob)
                .next()
                .expect("bob receives his knockback")
                .velocity
                .0
                .z;
            match gait {
                Gait::Walk => {
                    assert!(pushed > 0.0, "{}: {pushed} <= 0", case.name);
                    walk_push = Some(pushed);
                }
                Gait::Sprint => {
                    let walk = walk_push.expect("the walk row comes first");
                    assert!(pushed > walk, "{}: {pushed} <= {walk}", case.name);
                    assert!(!sprinting, "{}: the sprint ends", case.name);
                }
            }
        }
    }
}

#[test]
fn trk_id_004_an_attack_before_the_accept_of_a_dimension_change_hits_no_mob() {
    let mut arena = Arena::start_in(
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        |_| {},
    );
    let overworld = arena.server.dim;
    let end = host_app::label_of(&arena.server.app, "minecraft:the_end");
    let (pig, id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
    arena.move_alice(overworld, end, "minecraft:the_end");
    arena.move_alice(end, overworld, "minecraft:overworld");
    set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
    arena.server.load(arena.alice);
    let (_, before) = arena
        .server
        .ticks_all_to(10, move |world| health(world, pig));
    arena.forget_disconnects();

    let alice = arena.alice_player;
    let (early, alice_pose) = arena.attack(pig, id, move |world| pose(world, alice));

    assert!(early.after_hit.is_none(), "the id is of the old dimension");
    assert!(!early.disconnected);

    confirm_teleport_and_move(&mut arena, alice_pose, DVec3::ZERO, |_| ());
    let (late, after) = arena.attack(pig, id, move |world| health(world, pig));

    assert_eq!(before - after, 1.0, "the id is of this dimension");
    assert!(!late.disconnected);
}

#[test]
fn trk_id_004_a_hit_on_a_player_before_the_accept_of_a_dimension_change_sweeps_no_mob() {
    let mut arena = Arena::start_in(
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        add_items,
    );
    let overworld = arena.server.dim;
    let end = host_app::label_of(&arena.server.app, "minecraft:the_end");
    let (pig, _) = arena.summon_pig(DVec3::new(7.4, 64.0, 10.5), Summoned::NoAi);
    arena.move_alice(overworld, end, "minecraft:the_end");
    arena.move_alice(end, overworld, "minecraft:overworld");
    for player in [arena.alice_player, arena.bob_player] {
        set_game_mode(&arena.server, player, GameMode::Survival);
    }
    arena.server.load(arena.alice);
    equip_iron_sword(&mut arena);
    let (alice, bob) = (arena.alice_player, arena.bob_player);
    let bob_id = player_network_id(arena.server.session_of(arena.bob).unwrap());

    let mut alice_pose = arena.alice_pose;
    for (accepted, case) in [(false, "before the accept"), (true, "after the accept")] {
        if accepted {
            confirm_teleport_and_move(&mut arena, alice_pose, DVec3::ZERO, |_| ());
        }
        let _ = arena.server.ticks_all(30);
        let before = arena.server.at_tick_start(move |world| {
            place(world, bob, DVec3::new(6.5, 64.0, 10.5));
            ground(world, alice, true);
            (health(world, bob), health(world, pig))
        });

        let (_, (bob_after, pig_after, pose_after)) = arena.attack(bob, bob_id, move |world| {
            (health(world, bob), health(world, pig), pose(world, alice))
        });
        let before = before.take().unwrap();
        alice_pose = pose_after;

        assert!(bob_after < before.0, "{case}: the hit on the player");
        assert_eq!(pig_after < before.1, accepted, "{case}: the sweep");
    }
}

fn the_attack_packet_that_arrives_first_hits_first() {
    let mut arena = Arena::start();
    set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
    set_game_mode(&arena.server, arena.bob_player, GameMode::Survival);
    let alice = arena.alice_player;
    arena
        .server
        .at_tick_start(move |world| place(world, alice, DVec3::new(5.5, 64.0, 10.5)));
    for (row, alice_first) in [(0.0, true), (2.0, false)] {
        let (pig, id) = arena.summon_pig(DVec3::new(7.0, 64.0, 10.5 + row), Summoned::NoAi);
        let (_, before) = arena
            .server
            .ticks_all_to(10, move |world| health(world, pig));
        let early = Instant::now();
        let late = early + std::time::Duration::from_millis(1);
        let (first, second) = if alice_first {
            (arena.alice, arena.bob)
        } else {
            (arena.bob, arena.alice)
        };
        let attack = ServerboundAttack {
            entity_id: VarInt(id),
        };
        arena.server.queue_arrived(second, &attack, late);
        arena.server.queue_arrived(first, &attack, early);
        let session = arena.server.session_of(arena.bob).unwrap();
        let (packets, after) = arena
            .server
            .ticks_all_to(3, move |world| health(world, pig));
        let seen = sent_to(session, packets);

        assert_eq!(before - after, 1.0, "alice first: {alice_first}");
        assert_eq!(
            decoded::<ClientboundDamageEvent>(&seen).len(),
            1,
            "alice first: {alice_first}: DMG-HIT-003 refuses the second hit"
        );
        let pushed = decoded::<ClientboundSetEntityMotion>(&seen)
            .into_iter()
            .find(|motion| motion.entity_id.0 == id)
            .expect("the viewer sees the knockback of the pig")
            .velocity
            .0
            .x;
        assert_eq!(
            pushed > 0.0,
            alice_first,
            "ATK-ORD-004: the first packet pushes the pig away from its attacker: {pushed}"
        );
    }
}

#[derive(Clone, Copy, Debug)]
enum OtherPig {
    HitLast,
    HitBetween,
}

fn velocity_after_two_hits(other_pig: OtherPig) -> DVec3 {
    let mut arena = Arena::start();
    set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
    set_game_mode(&arena.server, arena.bob_player, GameMode::Survival);
    let (alice, bob) = (arena.alice_player, arena.bob_player);
    arena.server.at_tick_start(move |world| {
        place(world, alice, DVec3::new(5.5, 64.0, 10.5));
        world.trigger(AttributeEdit::instance(
            bob,
            Attribute::AttackDamage,
            InstanceEdit::SetBase(5.0),
        ));
        world.trigger(AttributeEdit::instance(
            bob,
            Attribute::AttackKnockback,
            InstanceEdit::SetBase(1.0),
        ));
    });
    let (pig, pig_id) = arena.summon_pig(DVec3::new(7.0, 64.0, 10.5), Summoned::NoAiOnGround);
    let (_, other_id) = arena.summon_pig(DVec3::new(7.0, 64.0, 12.5), Summoned::NoAiOnGround);
    let _ = arena.server.ticks_all(10);
    let start = Instant::now();
    let order = match other_pig {
        OtherPig::HitLast => [
            (arena.alice, pig_id),
            (arena.bob, pig_id),
            (arena.alice, other_id),
        ],
        OtherPig::HitBetween => [
            (arena.alice, pig_id),
            (arena.alice, other_id),
            (arena.bob, pig_id),
        ],
    };
    for (millis, (player, id)) in (0..).zip(order) {
        arena.server.queue_arrived(
            player,
            &ServerboundAttack {
                entity_id: VarInt(id),
            },
            start + std::time::Duration::from_millis(millis),
        );
    }
    let (_, velocity) = arena
        .server
        .ticks_all_to(3, move |world| body_state(world, pig).velocity);
    velocity
}

fn a_hit_on_another_pig_between_two_hits_keeps_the_composed_knockback() {
    let adjacent = velocity_after_two_hits(OtherPig::HitLast);
    let between = velocity_after_two_hits(OtherPig::HitBetween);

    assert!(
        between.abs_diff_eq(adjacent, 1.0E-9),
        "the second knockback starts from the velocity after the first: {between} != {adjacent}"
    );
}

fn a_knockback_in_a_frozen_tick_moves_the_velocity_and_reaches_the_viewers() {
    let mut arena = Arena::start();
    set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
    let near = DVec3::new(6.5, 64.0, 10.5);
    let (pig, id) = arena.summon_pig(near, Summoned::Ai);
    arena.server.freeze();
    let (_, before) = arena
        .server
        .ticks_all_to(2, move |world| body_state(world, pig));

    arena.server.queue(
        arena.alice,
        &ServerboundAttack {
            entity_id: VarInt(id),
        },
    );
    let session = arena.server.session_of(arena.bob).unwrap();
    let mut seen = Vec::new();
    let mut listed = false;
    let mut after = before;
    let mut alice = DVec3::ZERO;
    let alice_player = arena.alice_player;
    for _ in 0..3 {
        let (packets, (mover, state, at)) = arena.server.ticks_all_to(1, move |world| {
            (
                world.resource::<Movers>().entities().contains(&pig),
                body_state(world, pig),
                translation(world, alice_player),
            )
        });
        seen.extend(sent_to(session, packets));
        listed |= mover;
        after = state;
        alice = at;
    }

    assert_eq!(
        after.position, before.position,
        "the frozen pig does not step"
    );
    assert_ne!(
        after.velocity, before.velocity,
        "ATK-KB-005: the knockback applies"
    );
    assert!(listed, "the knocked pig is a mover of its tick");
    let pushed = decoded::<ClientboundSetEntityMotion>(&seen)
        .into_iter()
        .find(|motion| motion.entity_id.0 == id)
        .expect("the viewer sees the knockback of the pig")
        .velocity
        .0;
    let away = (near - alice).with_y(0.0).normalize() * DEFAULT_KNOCKBACK;
    assert!(
        pushed.with_y(0.0).abs_diff_eq(away, 1.0E-4),
        "ATK-KB-005: the frozen tick sends the undamped knockback: {pushed} != {away}"
    );
}

fn a_pig_with_a_full_knockback_resistance_from_an_edit_keeps_its_velocity() {
    let mut arena = Arena::start();
    set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
    let near = DVec3::new(6.5, 64.0, 10.5);
    let (pig, id) = arena.summon_pig(near, Summoned::Ai);
    arena.server.at_tick_start(move |world| {
        world.trigger(AttributeEdit::instance(
            pig,
            Attribute::KnockbackResistance,
            InstanceEdit::SetBase(1.0),
        ));
    });
    arena.server.freeze();
    let (_, before) = arena
        .server
        .ticks_all_to(2, move |world| body_state(world, pig));

    let (attack, after) = arena.attack(pig, id, move |world| body_state(world, pig));

    assert!(attack.after_hit.is_some(), "the attack hits the pig");
    assert_eq!(after.velocity, before.velocity);
}

#[test]
fn strength_and_sweep_follow_the_state_of_the_attacker() {
    falling_full_strength_attack_deals_critical_damage_and_adds_exhaustion();
    grounded_sword_attack_sweeps_nearby_mob_without_extra_exhaustion();
    primary_and_sweep_compose_knockback_and_stamp_same_hit_tick();
    a_filter_cancels_a_sweep_hit_and_a_cancelled_primary_hit_has_no_sweep();
    atk_str_002_a_change_of_the_held_item_resets_the_attack_counter();
    atk_ord_001_an_attack_reads_the_move_and_the_slot_of_the_packets_before_it();
}

fn falling_full_strength_attack_deals_critical_damage_and_adds_exhaustion() {
    let mut arena = Arena::start();
    set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
    let (pig, id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
    let _ = arena.server.ticks_all(6);
    let alice = arena.alice_player;
    let before = arena.server.at_tick_start(move |world| {
        ground(world, alice, false);
        world.get_mut::<FallDistance>(alice).unwrap().0 = 1.5;
        (health(world, pig), exhaustion(world, alice))
    });

    let (_, (after_hp, after_exh)) = arena.attack(pig, id, move |world| {
        (health(world, pig), exhaustion(world, alice))
    });
    let (before_hp, before_exh) = before.take().unwrap();

    assert!(
        (before_hp - after_hp - 1.5).abs() < 1.0E-4,
        "critical hit deals 1.5x base damage: {before_hp} -> {after_hp}"
    );
    assert!(
        (after_exh - before_exh - 0.1).abs() < 1.0E-5,
        "accepted primary hit adds 0.1 exhaustion: {before_exh} -> {after_exh}"
    );
}

#[test]
fn the_saved_motion_of_a_player_does_not_change_the_knockback() {
    use mcrs_minecraft_engine_player_state::CarriedFileState;

    let mut arena = Arena::start();
    set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
    set_game_mode(&arena.server, arena.bob_player, GameMode::Survival);
    let _ = arena.server.ticks_all(6);
    let saved_motion = [0.4, 0.2, 0.0];
    let (alice, bob) = (arena.alice_player, arena.bob_player);
    arena.server.at_tick_start(move |world| {
        place(world, alice, DVec3::new(8.5, 64.0, 10.5));
        place(world, bob, DVec3::new(6.5, 64.0, 10.5));
        ground(world, bob, true);
        world.entity_mut(bob).insert(CarriedFileState {
            motion: saved_motion,
            ..CarriedFileState::default()
        });
    });
    let bob_id = mcrs_minecraft_engine_player_state::player_network_id(
        arena.server.session_of(arena.bob).unwrap(),
    );
    arena.server.queue(
        arena.alice,
        &ServerboundAttack {
            entity_id: VarInt(bob_id),
        },
    );
    let (packets, motion) = arena.server.ticks_all_to(2, move |world| {
        world.get::<CarriedFileState>(bob).unwrap().motion
    });
    let bob_packets = host_app::sent_to(arena.server.session_of(arena.bob).unwrap(), packets);
    let sent_velocity = own_decoded::<ClientboundSetEntityMotion>(&bob_packets)
        .next()
        .map(|motion| motion.velocity.0)
        .expect("bob must receive knockback velocity");
    let expected = DVec3::new(-DEFAULT_KNOCKBACK, 0.4, 0.0);
    assert!(
        sent_velocity.distance(expected) < 1.0E-3,
        "the save holds the motion of the last leave, not of now: {sent_velocity} != {expected}"
    );
    assert_eq!(
        motion, saved_motion,
        "the knockback does not write the save"
    );
}

fn add_watched_ai(app: &mut App) {
    app.add_plugins(WorldClockPlugin);
    app.insert_resource(AdvanceTime(false));
    app.add_plugins(WorldClockHostPlugin);
    add_pig_watch(app);
}

fn summon_watched_pig(server: &mut PlayServer, alice: Entity, near: DVec3) -> (Entity, i32) {
    use mcrs_minecraft_engine_mob_ai::MobAiState;

    server.queue(
        alice,
        &ServerboundChatCommand {
            command: Bounded(&format!(
                "summon minecraft:pig {} {} {} {{OnGround:1b}}",
                near.x, near.y, near.z
            )),
        },
    );
    let (_, (pig, id, key, next_tick_count)) = server.ticks_all_to(6, |world| {
        let entity = world
            .query_filtered::<Entity, With<MobAiState<PigWatch>>>()
            .single(world)
            .unwrap();
        let net_id = wire_id(
            world
                .get::<mcrs_minecraft_engine_entity_motion_state::MotionId>(entity)
                .unwrap()
                .0,
        )
        .0;
        let key = *world
            .get::<mcrs_minecraft_entity_key::EntityUuid>(entity)
            .unwrap();
        let age = world
            .get::<mcrs_minecraft_motion_state::Age>(entity)
            .unwrap()
            .get();
        (entity, net_id, key, u64::from(age).saturating_add(1))
    });
    if !mcrs_minecraft_mob_ai::is_full_evaluation(next_tick_count, key.phase_offset()) {
        let _ = server.ticks_all(1);
    }
    (pig, id)
}

fn atk_ord_005_ai_mob_sees_hit_record_and_knockback_in_the_same_tick() {
    use mcrs_minecraft_engine_mob_ai::MobAiState;
    use mcrs_minecraft_goals::MobGoals;
    use mcrs_minecraft_mob_view::{DamageCause, DamageRecord};
    use mcrs_minecraft_vanilla_mob_goals::PANIC;

    let Arena {
        mut server,
        alice,
        alice_player,
        ..
    } = Arena::start_with(add_watched_ai);
    set_game_mode(&server, alice_player, GameMode::Survival);
    server.at_tick_start(move |world| place(world, alice_player, DVec3::new(5.5, 64.0, 10.5)));
    let (pig, id) = summon_watched_pig(&mut server, alice, DVec3::new(6.5, 64.0, 10.5));
    let earlier = server.at_tick_start(move |world| {
        let turns = world
            .get::<MobAiState<PigWatch>>(pig)
            .unwrap()
            .0
            .turns
            .len();
        (turns, body_state(world, pig).position)
    });

    server.queue(
        alice,
        &ServerboundAttack {
            entity_id: VarInt(id),
        },
    );
    let panics = move |world: &mut World| {
        world
            .get::<MobGoals>(pig)
            .is_some_and(|goals| goals.is_running(PANIC))
    };
    let (_, (hit_tick, after, evaluations, last_damage, mut panicked)) =
        server.ticks_all_to(1, move |world| {
            let hit_tick =
                last_hit_tick(world, pig).expect("AI must see the hit record in the same tick");
            let after = body_state(world, pig);
            let ai = &world.get::<MobAiState<PigWatch>>(pig).unwrap().0;
            let (evaluations, last_damage) =
                (ai.turns.len(), ai.turns.last().and_then(|turn| turn.damage));
            (hit_tick, after, evaluations, last_damage, panics(world))
        });
    let (evals_before, before) = earlier.take().unwrap();
    assert!(
        evaluations > evals_before,
        "ATK-ORD-005: mob AI must evaluate on the attack tick"
    );
    assert_eq!(
        last_damage,
        Some(DamageRecord {
            tick: hit_tick,
            cause: DamageCause::Panic,
        }),
        "ATK-ORD-005: mob AI must observe the panic-causing player_attack hit in the same tick"
    );
    assert!(
        after.position.x - before.x > DEFAULT_KNOCKBACK / 2.0,
        "ATK-ORD-005: AI travel step must see knockback velocity in the same tick: before={before} after={after:?}"
    );
    for _ in 0..10 {
        if panicked {
            break;
        }
        panicked = server.ticks_all_to(1, panics).1;
    }
    assert!(
        panicked,
        "ATK-ORD-005: pig panic goal starts within 10 ticks"
    );
}

fn equip_iron_sword(arena: &mut Arena) {
    use mcrs_minecraft_engine_slots::{InSlot, Selected, Slots};
    use mcrs_minecraft_item_key::item_keys::Item;
    use mcrs_minecraft_item_stack::{Count, Kind, Patch};
    use mcrs_minecraft_registries::CurrentRegistries;
    use mcrs_minecraft_resource::Registered;

    let alice = arena.alice_player;
    arena.server.at_tick_start(move |world| {
        let sword_id = world
            .resource::<CurrentRegistries>()
            .id_of(Item::REGISTRY.location(), Item::IronSword.location())
            .expect("iron sword exists in item registry");
        world
            .entity_mut(alice)
            .insert_if_new((Slots::new(9), Selected(0)));
        world.spawn((
            Kind(sword_id),
            Count::ONE,
            Patch::default(),
            InSlot::new_raw(alice, 0),
        ));
        world.flush();
    });
}

fn confirm_teleport_and_move<R: Send + 'static>(
    arena: &mut Arena,
    pose: Pose,
    delta: DVec3,
    read: impl FnOnce(&mut World) -> R + Send + 'static,
) -> R {
    use mcrs_minecraft_core::Look;
    use mcrs_minecraft_protocol_serverbound::MoveFlags;
    use mcrs_minecraft_protocol_serverbound::serverbound::{
        ServerboundAcceptTeleportation, ServerboundMovePlayerPos,
    };

    if let Some(id) = pose.pending {
        arena.server.queue(
            arena.alice,
            &ServerboundAcceptTeleportation {
                teleport_id: VarInt(id),
                position: pose.position.into(),
                look: Look::default(),
            },
        );
        let _ = arena.server.ticks_all(2);
    }
    arena.server.queue(
        arena.alice,
        &ServerboundMovePlayerPos {
            position: (pose.position + delta).into(),
            flags: MoveFlags::new().with_on_ground(true),
        },
    );
    arena.server.ticks_all_to(6, read).1
}

fn grounded_sword_attack_sweeps_nearby_mob_without_extra_exhaustion() {
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientTickEnd;

    let mut arena = Arena::start_with(add_items);
    set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
    equip_iron_sword(&mut arena);

    let (primary, primary_id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
    let (nearby, nearby_id) = arena.summon_pig(DVec3::new(7.4, 64.0, 10.5), Summoned::NoAi);
    let _ = arena.server.ticks_all(6);
    let alice = arena.alice_player;
    let before = arena.server.at_tick_start(move |world| {
        ground(world, alice, true);
        (health(world, nearby), exhaustion(world, alice))
    });

    arena.server.queue(
        arena.alice,
        &ServerboundAttack {
            entity_id: VarInt(primary_id),
        },
    );
    let (_, sweep_vel) = arena
        .server
        .ticks_all_to(1, move |world| body_state(world, nearby).velocity);
    let (nearby_before_hp, before_exh) = before.take().unwrap();
    assert!(
        sweep_vel.z > 0.5 && sweep_vel.x < -0.05,
        "ATK-SWP-002: sweep applies default radial push followed by 0.4 push along look yaw=0: {sweep_vel}"
    );
    arena.server.queue(
        arena.alice,
        &ServerboundAttack {
            entity_id: VarInt(nearby_id),
        },
    );
    let (_, (nearby_after_hp, after_exh, alice_pose)) =
        arena.server.ticks_all_to(2, move |world| {
            (
                health(world, nearby),
                exhaustion(world, alice),
                pose(world, alice),
            )
        });
    assert!(
        (nearby_before_hp - nearby_after_hp - 1.0).abs() < 1.0E-4,
        "sweep hit deals (1 + 0 * A) * 1.0 = 1.0 damage: {nearby_before_hp} -> {nearby_after_hp}"
    );
    assert!(
        (after_exh - before_exh - 0.1).abs() < 1.0E-5,
        "sweep hit and rejected next-tick attack must not add extra exhaustion: {before_exh} -> {after_exh}"
    );

    let (moved_sq, nearby_fast_before) = confirm_teleport_and_move(
        &mut arena,
        alice_pose,
        DVec3::new(0.0, 0.0, 0.5),
        move |world| (last_move_sq(world, alice), health(world, nearby)),
    );
    assert!(moved_sq > 0.2);
    let (_, nearby_fast_after) =
        arena.attack(primary, primary_id, move |world| health(world, nearby));
    assert_eq!(
        nearby_fast_after, nearby_fast_before,
        "fast horizontal move suppresses sweep attack"
    );

    arena.server.queue(arena.alice, &ServerboundClientTickEnd);
    let _ = arena.server.ticks_all(1);
    arena.server.queue(arena.alice, &ServerboundClientTickEnd);
    let (_, idle_sq) = arena
        .server
        .ticks_all_to(1, move |world| last_move_sq(world, alice));
    assert_eq!(
        idle_sq, 0.0,
        "client_tick_end without a move packet clears LastMove"
    );
}

fn primary_and_sweep_compose_knockback_and_stamp_same_hit_tick() {
    let mut arena = Arena::start_with(add_items);
    set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
    set_game_mode(&arena.server, arena.bob_player, GameMode::Survival);
    equip_iron_sword(&mut arena);
    let (primary, primary_id) =
        arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAiOnGround);
    let (shared, shared_id) = arena.summon_pig(DVec3::new(7.4, 64.0, 10.5), Summoned::NoAiOnGround);
    let _ = arena.server.ticks_all(6);
    let (alice, bob) = (arena.alice_player, arena.bob_player);
    arena.server.at_tick_start(move |world| {
        ground(world, alice, true);
        place(world, bob, DVec3::new(8.4, 64.0, 10.5));
        world.trigger(AttributeEdit::instance(
            bob,
            Attribute::AttackDamage,
            InstanceEdit::SetBase(0.5),
        ));
    });
    let _ = arena.server.ticks_all(1);

    arena.server.queue(
        arena.bob,
        &ServerboundAttack {
            entity_id: VarInt(shared_id),
        },
    );
    arena.server.queue(
        arena.alice,
        &ServerboundAttack {
            entity_id: VarInt(primary_id),
        },
    );
    let (_, (primary_tick, shared_tick, vel)) = arena.server.ticks_all_to(1, move |world| {
        (
            last_hit_tick(world, primary).expect("primary pig records hit"),
            last_hit_tick(world, shared).expect("shared pig records sweep hit"),
            body_state(world, shared).velocity,
        )
    });

    assert_eq!(
        shared_tick, primary_tick,
        "sweep follow-up hit stamps the same hit_tick as primary hit"
    );

    assert!(
        vel.x < -0.1 && vel.x > -0.25 && vel.y > 0.25 && vel.y < 0.45 && vel.z > 0.3,
        "primary + sweep compose from primary-updated velocity instead of stale body velocity: {vel}"
    );
}

fn a_filter_cancels_a_sweep_hit_and_a_cancelled_primary_hit_has_no_sweep() {
    for (cancel_primary, cancel_nearby, lost) in
        [(false, false, 1.0), (false, true, 0.0), (true, false, 0.0)]
    {
        let mut arena = Arena::start_with(add_items);
        set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
        equip_iron_sword(&mut arena);
        let (primary, id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
        let (nearby, _) = arena.summon_pig(DVec3::new(7.4, 64.0, 10.5), Summoned::NoAi);
        let alice = arena.alice_player;
        let before = arena.server.at_tick_start(move |world| {
            for (pig, cancel) in [(primary, cancel_primary), (nearby, cancel_nearby)] {
                if cancel {
                    world.entity_mut(pig).insert(Cancelled);
                }
            }
            ground(world, alice, true);
            health(world, nearby)
        });

        let (_, after) = arena.attack(primary, id, move |world| health(world, nearby));

        assert_eq!(
            before.take().unwrap() - after,
            lost,
            "ATK-ORD-002, ATK-ORD-003: cancelled primary {cancel_primary}, nearby {cancel_nearby}"
        );
    }
}

fn add_items(app: &mut App) {
    app.insert_resource(test_item_table());
    app.add_plugins((VanillaItemEntityPlugin, InventoryPersistencePlugin));
}

fn atk_str_002_a_change_of_the_held_item_resets_the_attack_counter() {
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCarriedItem;

    for (slot, lost) in [(0, 1.0), (1, 0.208)] {
        let mut arena = Arena::start_with(add_items);
        set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
        equip_iron_sword(&mut arena);
        let (pig, id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
        let before = arena.server.at_tick_start(move |world| health(world, pig));

        arena
            .server
            .queue(arena.alice, &ServerboundSetCarriedItem { slot });
        let _ = arena.server.ticks_all(1);
        let (_, after) = arena.attack(pig, id, move |world| health(world, pig));

        let taken = before.take().unwrap() - after;
        assert!(
            (taken - lost).abs() < 1.0E-4,
            "slot {slot}: {taken} != {lost}"
        );
    }
}

fn atk_ord_001_an_attack_reads_the_move_and_the_slot_of_the_packets_before_it() {
    use mcrs_minecraft_protocol_serverbound::MoveFlags;
    use mcrs_minecraft_protocol_serverbound::serverbound::{
        ServerboundMovePlayerStatusOnly, ServerboundSetCarriedItem,
    };

    for (slot, swept) in [(0, 1.0), (1, 0.0)] {
        let mut arena = Arena::start_with(add_items);
        set_game_mode(&arena.server, arena.alice_player, GameMode::Survival);
        equip_iron_sword(&mut arena);
        let alice_pose = arena.alice_pose;
        confirm_teleport_and_move(&mut arena, alice_pose, DVec3::ZERO, |_| ());
        let (primary, id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
        let (nearby, _) = arena.summon_pig(DVec3::new(7.4, 64.0, 10.5), Summoned::NoAi);
        let alice = arena.alice_player;
        let before = arena.server.at_tick_start(move |world| {
            ground(world, alice, false);
            world.get_mut::<FallDistance>(alice).unwrap().0 = 1.5;
            [health(world, primary), health(world, nearby)]
        });

        arena
            .server
            .queue(arena.alice, &ServerboundSetCarriedItem { slot });
        arena.server.queue(
            arena.alice,
            &ServerboundMovePlayerStatusOnly {
                flags: MoveFlags::new().with_on_ground(true),
            },
        );
        let (_, after) = arena.attack(primary, id, move |world| {
            [health(world, primary), health(world, nearby)]
        });
        let before = before.take().unwrap();

        assert_eq!(
            [before[0] - after[0], before[1] - after[1]],
            [1.0, swept],
            "slot {slot}: the landing stops the critical attack and the slot selects the sweep"
        );
    }
}
