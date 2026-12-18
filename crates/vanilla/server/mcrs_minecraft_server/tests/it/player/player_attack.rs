use bevy_app::{App, FixedUpdate, Last};
use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use bevy_time::TimeUpdateStrategy;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_damage::{Defence, Vitals};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_damage::{DamageSet, PendingHits};
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, GameRules};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_host::BirthClockPlugin;
use mcrs_minecraft_engine_player_state::PlayerSprinting;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_attribute::{AttributeInstances, InstanceEdit};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, Decode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundSetEntityMotion,
};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    PlayerCommandAction, ServerboundAttack, ServerboundChatCommand, ServerboundPlayerCommand,
    ServerboundPlayerLoaded,
};
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_server::{
    VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin, VanillaPlayerAttackPlugin,
};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer, replicated, sent_to};
use crate::mob::mob_replication::mob_entities;

const ALICE: Uuid = Uuid::from_u128(111);
const BOB: Uuid = Uuid::from_u128(222);
const DEFAULT_KNOCKBACK: f64 = 0.4000000059604645;

#[derive(Component)]
struct Cancelled;

fn cancel_hits(mut pending: ResMut<PendingHits>, cancelled: Query<(), With<Cancelled>>) {
    pending.retain(|request| !cancelled.contains(request.target));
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
    app.add_systems(Last, capture);
}

struct Arena {
    server: PlayServer,
    alice: Entity,
    bob: Entity,
    alice_player: Entity,
    bob_player: Entity,
}

impl Arena {
    fn start() -> Self {
        let mut app = host_app::make_host_app();
        app.add_plugins(BirthClockPlugin);
        app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        app.add_plugins(CommandPlugin::<VanillaCommands>::new());
        app.add_plugins(VanillaCommandsPlugin);
        app.add_plugins((
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaPlayerAttackPlugin,
        ));
        app.add_dimension_plugin(cancel_plugin);
        app.add_dimension_plugin(capture_plugin);
        let mut server = PlayServer::start(app, &[(ALICE, 2)], 0);
        load_stone_column(&mut server);
        let (alice, _) = server.join(ALICE, "Alice");
        let (bob, _) = server.join(BOB, "Bob");
        server.queue(alice, &ServerboundPlayerLoaded);
        server.queue(bob, &ServerboundPlayerLoaded);
        let _ = server.ticks_all(2);
        let alice_player = server.player(alice);
        let bob_player = server.player(bob);
        server
            .world()
            .get_mut::<Transform>(bob_player)
            .unwrap()
            .translation = DVec3::new(8.5, 64.0, 10.5);
        Self {
            server,
            alice,
            bob,
            alice_player,
            bob_player,
        }
    }

    fn set_mode(&mut self, player: Entity, mode: GameMode) {
        self.server
            .world()
            .get_mut::<PlayerGameMode>(player)
            .unwrap()
            .0 = mode;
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
        let _ = self.server.ticks_all(10);
        let pig = mob_entities(&mut self.server)
            .pop()
            .expect("the summon makes a pig");
        (pig.entity, wire_id(pig.id).0)
    }

    fn target(&mut self, target: Target, near: DVec3) -> (Entity, i32) {
        match target {
            Target::Bob { pvp, .. } => {
                self.server
                    .world()
                    .resource_mut::<GameRules>()
                    .set(GameRule::Pvp, i32::from(pvp));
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
                self.server.world().get_mut::<Vitals>(pig.0).unwrap().health = 1.0;
                pig
            }
            Target::FarPig => self.summon_pig(DVec3::new(14.5, 64.0, 15.5), Summoned::NoAi),
            Target::InvulnerablePig => {
                let pig = self.summon_pig(near, Summoned::NoAi);
                self.server
                    .world()
                    .get_mut::<Defence>(pig.0)
                    .unwrap()
                    .invulnerable = true;
                pig
            }
            Target::CancelledPig => {
                let pig = self.summon_pig(near, Summoned::NoAi);
                self.server.world().entity_mut(pig.0).insert(Cancelled);
                pig
            }
            Target::UnknownId => (self.summon_pig(near, Summoned::NoAi).0, i32::MAX),
        }
    }

    fn health(&mut self, entity: Entity) -> f32 {
        self.server.world().get::<Vitals>(entity).unwrap().health
    }

    fn attack(&mut self, target: Entity, id: i32) -> Attack {
        self.server.queue(
            self.alice,
            &ServerboundAttack {
                entity_id: VarInt(id),
            },
        );
        let session = self.server.session_of(self.bob).unwrap();
        let before = *self.server.world().get::<Vitals>(target).unwrap();
        let mut packets = Vec::new();
        let mut after_hit = None;
        for _ in 0..3 {
            packets.extend(self.server.ticks_all(1));
            let now = *self.server.world().get::<Vitals>(target).unwrap();
            if after_hit.is_none() && now.health != before.health {
                after_hit = Some(now);
            }
        }
        Attack {
            seen: sent_to(session, packets),
            after_hit,
        }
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

    fn alice_disconnected(&mut self) -> bool {
        let session = self.server.session_of(self.alice).unwrap();
        std::mem::take(&mut self.server.world().resource_mut::<Captured>().0)
            .iter()
            .any(|packet| {
                matches!(
                    (&packet.target, &packet.data),
                    (PacketTarget::SinglePlayer(target), PacketPayload::Disconnect(_))
                        if *target == session
                )
            })
    }
}

struct Attack {
    seen: Vec<PacketPayload>,
    after_hit: Option<Vitals>,
}

fn decoded<P: Packet + for<'a> Decode<'a>>(packets: &[PacketPayload]) -> Vec<P> {
    replicated(packets)
        .into_iter()
        .filter(|(id, _)| *id == P::ID)
        .map(|(_, bytes)| P::decode(&mut bytes.as_slice()).unwrap())
        .collect()
}

fn assert_pushed_away(
    arena: &mut Arena,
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
    let alice = arena
        .server
        .world()
        .get::<Transform>(arena.alice_player)
        .unwrap()
        .translation;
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
    InvulnerablePig,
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

const CASES: [Case; 14] = [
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
        name: "an invulnerable pig hit in survival",
        attacker: GameMode::Survival,
        target: Target::InvulnerablePig,
        lost: 0.0,
        ends: Ends::Unchecked,
    },
    Case {
        name: "an invulnerable pig hit in creative",
        attacker: GameMode::Creative,
        target: Target::InvulnerablePig,
        lost: 1.0,
        ends: Ends::Hurt,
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

fn assert_ends(case: &Case, after_hit: Option<Vitals>) {
    match case.ends {
        Ends::Unchecked => {}
        Ends::Hurt => {
            let vitals = after_hit.expect("the hit changes the health");
            assert_eq!(
                (vitals.hurt_time, vitals.damage_cooldown),
                (9, 19),
                "{}: ATK-ORD-005 counts the hit down in its tick",
                case.name
            );
        }
        Ends::Dying => {
            let vitals = after_hit.expect("the hit changes the health");
            assert_eq!(
                vitals.death_time,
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
    app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    app.add_plugins(VanillaPlayerAttackPlugin);
    let mut server = PlayServer::start(app, &[], 0);
    let _ = server.ticks_all(20);
    let before = birth_tick(&mut server);
    let (alice, _) = server.join(ALICE, "Alice");
    let after = birth_tick(&mut server);
    let player = server.player(alice);
    let counter = *server.world().get::<AttackCounter>(player).unwrap();
    assert!(before > 0, "the clock runs before the join");
    assert!(
        (before..=after).contains(&counter.reset_at),
        "the counter starts at 0 in the tick of the join, not at the start of the clock: {} outside {before}..={after}",
        counter.reset_at
    );
}

fn birth_tick(server: &mut PlayServer) -> u64 {
    server.world().resource::<BirthClock>().0
}

#[test]
fn the_server_accepts_or_refuses_an_attack() {
    let mut arena = Arena::start();
    arena.set_mode(arena.bob_player, GameMode::Survival);
    let mut walk_push = None;
    for (index, case) in CASES.iter().enumerate() {
        arena.set_mode(arena.alice_player, case.attacker);
        let near = DVec3::new(5.5 + index as f64, 64.0, 10.5);
        let (target, id) = arena.target(case.target, near);
        let _ = arena.server.ticks_all(10);
        let before = arena.health(target);

        if let Target::Bob {
            gait: Gait::Sprint, ..
        } = case.target
        {
            arena.start_sprint();
        }
        let _ = arena.alice_disconnected();
        let Attack {
            seen: to_bob,
            after_hit,
        } = arena.attack(target, id);
        let hurt = decoded::<ClientboundDamageEvent>(&to_bob).len();

        assert_eq!(before - arena.health(target), case.lost, "{}", case.name);
        assert_eq!(hurt, usize::from(case.lost > 0.0), "{}", case.name);
        assert_eq!(
            arena.alice_disconnected(),
            matches!(case.target, Target::Herself),
            "{}",
            case.name
        );
        assert_ends(case, after_hit);
        if let Target::Pig(summoned) = case.target
            && case.lost > 0.0
        {
            assert_pushed_away(&mut arena, case.name, id, near, summoned, &to_bob);
        }
        if let Target::Bob { pvp: true, gait } = case.target {
            let pushed = to_bob
                .iter()
                .filter_map(|payload| match payload {
                    PacketPayload::OwnEntityState(bytes) => {
                        let mut bytes = bytes.as_ref();
                        let id = VarInt::decode(&mut bytes).unwrap().0;
                        (id == ClientboundSetEntityMotion::ID)
                            .then(|| ClientboundSetEntityMotion::decode(&mut bytes).unwrap())
                    }
                    _ => None,
                })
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
                    let sprinting = arena
                        .server
                        .world()
                        .get::<PlayerSprinting>(arena.alice_player)
                        .unwrap()
                        .0;
                    assert!(!sprinting, "{}: the sprint ends", case.name);
                }
            }
        }
    }
}

#[test]
fn the_attack_packet_that_arrives_first_hits_first() {
    let mut arena = Arena::start();
    arena.set_mode(arena.alice_player, GameMode::Survival);
    arena.set_mode(arena.bob_player, GameMode::Survival);
    arena
        .server
        .world()
        .get_mut::<Transform>(arena.alice_player)
        .unwrap()
        .translation = DVec3::new(5.5, 64.0, 10.5);
    for (row, alice_first) in [(0.0, true), (2.0, false)] {
        let (pig, id) = arena.summon_pig(DVec3::new(7.0, 64.0, 10.5 + row), Summoned::NoAi);
        let _ = arena.server.ticks_all(10);
        let before = arena.health(pig);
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
        let seen = sent_to(session, arena.server.ticks_all(3));

        assert_eq!(
            before - arena.health(pig),
            1.0,
            "alice first: {alice_first}"
        );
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
    arena.set_mode(arena.alice_player, GameMode::Survival);
    arena.set_mode(arena.bob_player, GameMode::Survival);
    arena
        .server
        .world()
        .get_mut::<Transform>(arena.alice_player)
        .unwrap()
        .translation = DVec3::new(5.5, 64.0, 10.5);
    let mut attributes = arena
        .server
        .world()
        .get_mut::<AttributeInstances>(arena.bob_player)
        .unwrap();
    let _ = attributes.apply(Attribute::AttackDamage, &InstanceEdit::SetBase(5.0));
    let _ = attributes.apply(Attribute::AttackKnockback, &InstanceEdit::SetBase(1.0));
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
    let _ = arena.server.ticks_all(3);
    arena
        .server
        .world()
        .get::<MotionState>(pig)
        .unwrap()
        .0
        .body
        .velocity
}

#[test]
fn a_hit_on_another_pig_between_two_hits_keeps_the_composed_knockback() {
    let adjacent = velocity_after_two_hits(OtherPig::HitLast);
    let between = velocity_after_two_hits(OtherPig::HitBetween);

    assert!(
        between.abs_diff_eq(adjacent, 1.0E-9),
        "the second knockback starts from the velocity after the first: {between} != {adjacent}"
    );
}

#[test]
fn weapon_attributes_cooldown_and_damage_match_vanilla_for_sword_and_axe() {
    use mcrs_minecraft_engine_item::HolderCommandsExt;
    use mcrs_minecraft_engine_registries::install_item_table;
    use mcrs_minecraft_engine_slots::Selected;
    use mcrs_minecraft_item_key::item_keys::Item;
    use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCarriedItem;
    use mcrs_minecraft_registry_fixtures::test_item_table;
    use mcrs_minecraft_server::{VanillaEquipmentAttributesPlugin, VanillaItemEntityPlugin};

    let mut app = host_app::make_host_app();
    install_item_table(app.world_mut(), test_item_table()).unwrap();
    app.add_plugins(BirthClockPlugin);
    app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    app.add_plugins((
        CommandPlugin::<VanillaCommands>::new(),
        VanillaCommandsPlugin,
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaEquipmentAttributesPlugin,
        VanillaItemEntityPlugin,
        VanillaPlayerAttackPlugin,
    ));
    let mut server = PlayServer::start(app, &[(ALICE, 4)], 0);
    load_stone_column(&mut server);
    let (alice, _) = server.join(ALICE, "Alice");
    server.queue(alice, &ServerboundPlayerLoaded);
    let _ = server.ticks_all(2);
    let player = server.player(alice);
    {
        let world = server.world();
        world.get_mut::<PlayerGameMode>(player).unwrap().0 = GameMode::Survival;
        world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(6.0, 64.0, 10.5);
        let mut inv = vec![None; 41];
        inv[0] = Some(ItemStack::new(
            Kind(Item::DiamondSword.id().number()),
            Count::ONE,
        ));
        inv[1] = Some(ItemStack::new(
            Kind(Item::DiamondAxe.id().number()),
            Count::ONE,
        ));
        world.commands().entity(player).load_inventory(inv);
        world.entity_mut(player).insert(Selected(0));
        world.flush();
    }
    let _ = server.ticks_all(3);

    let attrs = server.world().get::<AttributeInstances>(player).unwrap();
    assert!(
        (attrs.value(Attribute::AttackDamage).unwrap() - 7.0).abs() < 1e-6,
        "diamond sword AttackDamage should be 7.0, got {:?}",
        attrs.value(Attribute::AttackDamage)
    );
    assert!(
        (attrs.value(Attribute::AttackSpeed).unwrap() - 1.6).abs() < 1e-6,
        "diamond sword AttackSpeed should be 1.6, got {:?}",
        attrs.value(Attribute::AttackSpeed)
    );

    let summon = "summon minecraft:pig 7.5 64 10.5 {NoAI:1b,OnGround:1b}";
    server.queue(
        alice,
        &ServerboundChatCommand {
            command: Bounded(summon),
        },
    );
    let _ = server.ticks_all(15);
    let pig1 = mob_entities(&mut server).pop().expect("pig 1 spawned");
    let pig1_id = wire_id(pig1.id).0;
    assert_eq!(
        server.world().get::<Vitals>(pig1.entity).unwrap().health,
        10.0
    );

    server.queue(
        alice,
        &ServerboundAttack {
            entity_id: VarInt(pig1_id),
        },
    );
    let _ = server.ticks_all(2);
    let hp_after_charged = server.world().get::<Vitals>(pig1.entity).unwrap().health;
    assert!(
        (hp_after_charged - 3.0).abs() < 1e-4,
        "fully charged diamond sword hit should deal 7.0 dmg (10 -> 3), got {hp_after_charged}"
    );

    server.queue(
        alice,
        &ServerboundChatCommand {
            command: Bounded("summon minecraft:pig 7.5 64 11.5 {NoAI:1b,OnGround:1b}"),
        },
    );
    let _ = server.ticks_all(2);
    let pig2 = mob_entities(&mut server)
        .into_iter()
        .find(|m| m.entity != pig1.entity)
        .expect("pig 2 spawned");
    let pig2_id = wire_id(pig2.id).0;
    server.queue(
        alice,
        &ServerboundAttack {
            entity_id: VarInt(pig2_id),
        },
    );
    let _ = server.ticks_all(2);
    let hp_after_spam = server.world().get::<Vitals>(pig2.entity).unwrap().health;
    let spam_dmg = 10.0 - hp_after_spam;
    assert!(
        spam_dmg > 1.0 && spam_dmg < 4.0,
        "un-charged sword spam hit should deal reduced damage (<4.0), dealt {spam_dmg}"
    );

    server.queue(alice, &ServerboundSetCarriedItem { slot: 1 });
    let _ = server.ticks_all(2);
    let attrs = server.world().get::<AttributeInstances>(player).unwrap();
    assert!(
        (attrs.value(Attribute::AttackDamage).unwrap() - 9.0).abs() < 1e-6,
        "diamond axe AttackDamage should be 9.0, got {:?}",
        attrs.value(Attribute::AttackDamage)
    );
    assert!(
        (attrs.value(Attribute::AttackSpeed).unwrap() - 1.0).abs() < 1e-6,
        "diamond axe AttackSpeed should be 1.0, got {:?}",
        attrs.value(Attribute::AttackSpeed)
    );
    let reset_after_swap = server
        .world()
        .get::<AttackCounter>(player)
        .unwrap()
        .reset_at;
    let now_tick = server.world().resource::<BirthClock>().0;
    assert!(
        now_tick.saturating_sub(reset_after_swap) <= 2,
        "switching weapon must reset server AttackCounter"
    );

    server.queue(
        alice,
        &ServerboundChatCommand {
            command: Bounded("summon minecraft:pig 7.5 64 9.5 {NoAI:1b,OnGround:1b}"),
        },
    );
    let _ = server.ticks_all(21);
    let pig3 = mob_entities(&mut server)
        .into_iter()
        .find(|m| m.entity != pig1.entity && m.entity != pig2.entity)
        .expect("pig 3 spawned");
    let pig3_id = wire_id(pig3.id).0;
    server.queue(
        alice,
        &ServerboundAttack {
            entity_id: VarInt(pig3_id),
        },
    );
    let _ = server.ticks_all(2);
    let hp_after_axe = server.world().get::<Vitals>(pig3.entity).unwrap().health;
    assert!(
        (hp_after_axe - 1.0).abs() < 1e-4,
        "fully charged diamond axe hit should deal 9.0 dmg (10 -> 1), got {hp_after_axe}"
    );

    server.queue(alice, &ServerboundSetCarriedItem { slot: 2 });
    let _ = server.ticks_all(2);
    let attrs = server.world().get::<AttributeInstances>(player).unwrap();
    assert!((attrs.value(Attribute::AttackDamage).unwrap() - 1.0).abs() < 1e-6);
    assert!((attrs.value(Attribute::AttackSpeed).unwrap() - 4.0).abs() < 1e-6);
}
