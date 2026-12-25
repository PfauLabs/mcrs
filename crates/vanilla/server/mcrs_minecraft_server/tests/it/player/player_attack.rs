use bevy_app::{App, FixedUpdate, Last};
use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_enchantment::{EnchantmentLevel, Enchantments};
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_damage::{DamageSet, HitRecord, PendingHits};
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, GameRules};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_host::{BirthClockPlugin, WorldClockHostPlugin};
use mcrs_minecraft_engine_item::{StackCommandsExt, Stacks};
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_mob_effect::MobEffectPlugin;
use mcrs_minecraft_engine_player_state::PlayerSprinting;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_engine_slots::InSlot;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_inventory_menu::inventory_index;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::{Count, Durability, Kind, Patch};
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_player_holders::EnchantmentEffectsPlugin;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundSetEntityMotion,
};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    PlayerCommandAction, ServerboundAttack, ServerboundChatCommand, ServerboundPlayerCommand,
    ServerboundPlayerLoaded,
};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_resource::{Registered, ResourceLocation};
use mcrs_minecraft_server::{
    VanillaBlocksPlugin, VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin,
    VanillaItemEntityPlugin, VanillaPlayerAttackPlugin,
};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_enchantment::EnchantmentPlugin;
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, HealthView, PlayServer, decoded, own_decoded, sent_to};
use crate::mob::mob_replication::mob_entities;
use crate::mob::pig_watch::{PigWatch, add_pig_watch};

const ALICE: Uuid = Uuid::from_u128(111);
const BOB: Uuid = Uuid::from_u128(222);
const DEFAULT_KNOCKBACK: f64 = 0.4000000059604645;

#[derive(Component)]
struct Cancelled;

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
        Self::start_with(|_| {})
    }

    fn start_with(add_plugins: fn(&mut App)) -> Self {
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
                host_app::set_health(self.server.world(), pig.0, 1.0);
                pig
            }
            Target::FarPig => self.summon_pig(DVec3::new(14.5, 64.0, 15.5), Summoned::NoAi),
            Target::CancelledPig => {
                let pig = self.summon_pig(near, Summoned::NoAi);
                self.server.world().entity_mut(pig.0).insert(Cancelled);
                pig
            }
            Target::UnknownId => (self.summon_pig(near, Summoned::NoAi).0, i32::MAX),
        }
    }

    fn health(&mut self, entity: Entity) -> f32 {
        host_app::health_view(self.server.world(), entity)
            .unwrap()
            .health
            .health
    }

    fn attack(&mut self, target: Entity, id: i32) -> Attack {
        self.server.queue(
            self.alice,
            &ServerboundAttack {
                entity_id: VarInt(id),
            },
        );
        let session = self.server.session_of(self.bob).unwrap();
        let before = host_app::health_view(self.server.world(), target).unwrap();
        let mut packets = Vec::new();
        let mut after_hit = None;
        for _ in 0..3 {
            packets.extend(self.server.ticks_all(1));
            let now = host_app::health_view(self.server.world(), target).unwrap();
            if after_hit.is_none() && now.health.health != before.health.health {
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
                    (PacketTarget::SinglePlayer(target), PacketPayload::Disconnect { .. })
                        if *target == session
                )
            })
    }
}

struct Attack {
    seen: Vec<PacketPayload>,
    after_hit: Option<HealthView>,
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
        arena
            .server
            .set_game_mode(arena.alice_player, GameMode::Survival);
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
        let _ = arena.server.ticks_all(3);
        let last = (arena.server.world().get::<HitRecord>(pig))
            .and_then(|record| record.state().last())
            .map(|hit| hit.tick);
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
    arena
        .server
        .set_game_mode(arena.bob_player, GameMode::Survival);
    let mut walk_push = None;
    for (index, case) in CASES.iter().enumerate() {
        arena
            .server
            .set_game_mode(arena.alice_player, case.attacker);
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
                    let sprinting = arena
                        .server
                        .world()
                        .get::<PlayerSprinting>(arena.alice_player)
                        .unwrap()
                        .is_sprinting();
                    assert!(!sprinting, "{}: the sprint ends", case.name);
                }
            }
        }
    }
}

fn the_attack_packet_that_arrives_first_hits_first() {
    let mut arena = Arena::start();
    arena
        .server
        .set_game_mode(arena.alice_player, GameMode::Survival);
    arena
        .server
        .set_game_mode(arena.bob_player, GameMode::Survival);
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
    arena
        .server
        .set_game_mode(arena.alice_player, GameMode::Survival);
    arena
        .server
        .set_game_mode(arena.bob_player, GameMode::Survival);
    arena
        .server
        .world()
        .get_mut::<Transform>(arena.alice_player)
        .unwrap()
        .translation = DVec3::new(5.5, 64.0, 10.5);
    let bob = arena.bob_player;
    let world = arena.server.world();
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
        .get::<Body>(pig)
        .unwrap()
        .state()
        .velocity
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
    arena
        .server
        .set_game_mode(arena.alice_player, GameMode::Survival);
    let near = DVec3::new(6.5, 64.0, 10.5);
    let (pig, id) = arena.summon_pig(near, Summoned::Ai);
    arena.server.freeze();
    let _ = arena.server.ticks_all(2);
    let body = |arena: &mut Arena| *arena.server.world().get::<Body>(pig).unwrap().state();
    let before = body(&mut arena);

    arena.server.queue(
        arena.alice,
        &ServerboundAttack {
            entity_id: VarInt(id),
        },
    );
    let session = arena.server.session_of(arena.bob).unwrap();
    let mut seen = Vec::new();
    let mut listed = false;
    for _ in 0..3 {
        seen.extend(sent_to(session, arena.server.ticks_all(1)));
        listed |= (arena.server.world().resource::<Movers>().entities()).contains(&pig);
    }

    let after = body(&mut arena);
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
    let alice = arena
        .server
        .world()
        .get::<Transform>(arena.alice_player)
        .unwrap()
        .translation;
    let away = (near - alice).with_y(0.0).normalize() * DEFAULT_KNOCKBACK;
    assert!(
        pushed.with_y(0.0).abs_diff_eq(away, 1.0E-4),
        "ATK-KB-005: the frozen tick sends the undamped knockback: {pushed} != {away}"
    );
}

fn a_pig_with_a_full_knockback_resistance_from_an_edit_keeps_its_velocity() {
    let mut arena = Arena::start();
    arena
        .server
        .set_game_mode(arena.alice_player, GameMode::Survival);
    let near = DVec3::new(6.5, 64.0, 10.5);
    let (pig, id) = arena.summon_pig(near, Summoned::Ai);
    arena.server.world().trigger(AttributeEdit::instance(
        pig,
        Attribute::KnockbackResistance,
        InstanceEdit::SetBase(1.0),
    ));
    arena.server.freeze();
    let _ = arena.server.ticks_all(2);
    let body = |arena: &mut Arena| *arena.server.world().get::<Body>(pig).unwrap().state();
    let before = body(&mut arena);

    let attack = arena.attack(pig, id);

    assert!(attack.after_hit.is_some(), "the attack hits the pig");
    assert_eq!(body(&mut arena).velocity, before.velocity);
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
    use mcrs_minecraft_engine_player_state::{ClientOnGround, PlayerFileState};

    let mut arena = Arena::start();
    arena
        .server
        .set_game_mode(arena.alice_player, GameMode::Survival);
    let (pig, id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
    let _ = arena.server.ticks_all(6);
    arena
        .server
        .world()
        .get_mut::<ClientOnGround>(arena.alice_player)
        .unwrap()
        .0 = false;
    arena
        .server
        .world()
        .get_mut::<PlayerFileState>(arena.alice_player)
        .unwrap()
        .fall_distance = 1.5;
    let before_hp = arena.health(pig);
    let before_exh = arena
        .server
        .world()
        .get::<PlayerFileState>(arena.alice_player)
        .unwrap()
        .food_exhaustion_level;

    let _ = arena.attack(pig, id);

    let after_hp = arena.health(pig);
    let after_exh = arena
        .server
        .world()
        .get::<PlayerFileState>(arena.alice_player)
        .unwrap()
        .food_exhaustion_level;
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
    use mcrs_minecraft_engine_player_state::{ClientOnGround, PlayerFileState};

    let mut arena = Arena::start();
    arena
        .server
        .set_game_mode(arena.alice_player, GameMode::Survival);
    arena
        .server
        .set_game_mode(arena.bob_player, GameMode::Survival);
    let _ = arena.server.ticks_all(6);
    arena
        .server
        .world()
        .get_mut::<Transform>(arena.alice_player)
        .unwrap()
        .translation = DVec3::new(8.5, 64.0, 10.5);
    arena
        .server
        .world()
        .get_mut::<Transform>(arena.bob_player)
        .unwrap()
        .translation = DVec3::new(6.5, 64.0, 10.5);
    arena
        .server
        .world()
        .get_mut::<ClientOnGround>(arena.bob_player)
        .unwrap()
        .0 = true;
    let saved_motion = [0.4, 0.2, 0.0];
    arena
        .server
        .world()
        .get_mut::<PlayerFileState>(arena.bob_player)
        .unwrap()
        .motion = saved_motion;
    let bob_id = mcrs_minecraft_engine_player_state::player_network_id(
        arena.server.session_of(arena.bob).unwrap(),
    );
    arena.server.queue(
        arena.alice,
        &ServerboundAttack {
            entity_id: VarInt(bob_id),
        },
    );
    let packets = arena.server.ticks_all(2);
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
        arena
            .server
            .world()
            .get::<PlayerFileState>(arena.bob_player)
            .unwrap()
            .motion,
        saved_motion,
        "the knockback does not write the save"
    );
}

const PANIC_GOAL: usize = 0;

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
    let _ = server.ticks_all(6);
    let (pig, id, key) = {
        let world = server.world();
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
        (entity, net_id, key)
    };
    let next_tick_count = {
        let world = server.world();
        let age = world
            .get::<mcrs_minecraft_motion_state::Age>(pig)
            .unwrap()
            .get();
        u64::from(age).saturating_add(1)
    };
    if !mcrs_minecraft_mob_ai::is_full_evaluation(next_tick_count, key.phase_offset()) {
        let _ = server.ticks_all(1);
    }
    (pig, id)
}

fn atk_ord_005_ai_mob_sees_hit_record_and_knockback_in_the_same_tick() {
    use mcrs_minecraft_engine_mob_ai::MobAiState;
    use mcrs_minecraft_mob_view::{DamageCause, DamageRecord};

    let Arena {
        mut server,
        alice,
        alice_player,
        ..
    } = Arena::start_with(add_watched_ai);
    server.set_game_mode(alice_player, GameMode::Survival);
    let world = server.world();
    world
        .get_mut::<Transform>(alice_player)
        .unwrap()
        .translation = DVec3::new(5.5, 64.0, 10.5);
    let (pig, id) = summon_watched_pig(&mut server, alice, DVec3::new(6.5, 64.0, 10.5));
    let evals_before = server
        .world()
        .get::<MobAiState<PigWatch>>(pig)
        .unwrap()
        .0
        .turns
        .len();
    let before = server.world().get::<Body>(pig).unwrap().state().position;

    server.queue(
        alice,
        &ServerboundAttack {
            entity_id: VarInt(id),
        },
    );
    let _ = server.ticks_all(1);
    let hit = server
        .world()
        .get::<HitRecord>(pig)
        .unwrap()
        .state()
        .last()
        .expect("AI must see the hit record in the same tick");
    let after = *server.world().get::<Body>(pig).unwrap().state();
    let (evaluations, last_damage, mut panicked) = {
        let ai = &server.world().get::<MobAiState<PigWatch>>(pig).unwrap().0;
        (
            ai.turns.len(),
            ai.turns.last().and_then(|turn| turn.damage),
            ai.goals.selector().is_running(PANIC_GOAL),
        )
    };
    assert!(
        evaluations > evals_before,
        "ATK-ORD-005: mob AI must evaluate on the attack tick"
    );
    assert_eq!(
        last_damage,
        Some(DamageRecord {
            tick: hit.tick,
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
        let _ = server.ticks_all(1);
        panicked = server
            .world()
            .get::<MobAiState<PigWatch>>(pig)
            .unwrap()
            .0
            .goals
            .selector()
            .is_running(PANIC_GOAL);
    }
    assert!(
        panicked,
        "ATK-ORD-005: pig panic goal starts within 10 ticks"
    );
}

fn equip_iron_sword(arena: &mut Arena) {
    use mcrs_minecraft_engine_slots::{Selected, Slots};

    let sword_id = arena
        .server
        .world()
        .resource::<CurrentRegistries>()
        .id_of(Item::REGISTRY.location(), Item::IronSword.location())
        .expect("iron sword exists in item registry");
    arena
        .server
        .world()
        .entity_mut(arena.alice_player)
        .insert_if_new((Slots::new(9), Selected(0)));
    arena.server.world().spawn((
        Kind(sword_id),
        Count::ONE,
        Patch::default(),
        InSlot::new_raw(arena.alice_player, 0),
    ));
    arena.server.world().flush();
}

fn confirm_teleport_and_move(arena: &mut Arena, delta: DVec3) {
    use mcrs_minecraft_core::Look;
    use mcrs_minecraft_engine_player_state::TeleportSync;
    use mcrs_minecraft_protocol_serverbound::MoveFlags;
    use mcrs_minecraft_protocol_serverbound::serverbound::{
        ServerboundAcceptTeleportation, ServerboundMovePlayerPos,
    };

    let alice_pos = arena
        .server
        .world()
        .get::<Transform>(arena.alice_player)
        .unwrap()
        .translation;
    if let Some(id) = arena
        .server
        .world()
        .get::<TeleportSync>(arena.alice_player)
        .and_then(|teleport| teleport.pending())
        .map(|pending| pending.id)
    {
        arena.server.queue(
            arena.alice,
            &ServerboundAcceptTeleportation {
                teleport_id: VarInt(id),
                position: alice_pos.into(),
                look: Look::default(),
            },
        );
        let _ = arena.server.ticks_all(2);
    }
    arena.server.queue(
        arena.alice,
        &ServerboundMovePlayerPos {
            position: (alice_pos + delta).into(),
            flags: MoveFlags::new().with_on_ground(true),
        },
    );
    let _ = arena.server.ticks_all(6);
}

fn grounded_sword_attack_sweeps_nearby_mob_without_extra_exhaustion() {
    use mcrs_minecraft_engine_player_state::{ClientOnGround, LastMove, PlayerFileState};
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientTickEnd;

    let mut arena = Arena::start_with(add_items);
    arena
        .server
        .set_game_mode(arena.alice_player, GameMode::Survival);
    equip_iron_sword(&mut arena);

    let (primary, primary_id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
    let (nearby, nearby_id) = arena.summon_pig(DVec3::new(7.4, 64.0, 10.5), Summoned::NoAi);
    let _ = arena.server.ticks_all(6);
    arena
        .server
        .world()
        .get_mut::<ClientOnGround>(arena.alice_player)
        .unwrap()
        .0 = true;

    let nearby_before_hp = arena.health(nearby);
    let before_exh = arena
        .server
        .world()
        .get::<PlayerFileState>(arena.alice_player)
        .unwrap()
        .food_exhaustion_level;

    arena.server.queue(
        arena.alice,
        &ServerboundAttack {
            entity_id: VarInt(primary_id),
        },
    );
    let _ = arena.server.ticks_all(1);
    let sweep_vel = arena
        .server
        .world()
        .get::<Body>(nearby)
        .unwrap()
        .state()
        .velocity;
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
    let _ = arena.server.ticks_all(2);

    let nearby_after_hp = arena.health(nearby);
    let after_exh = arena
        .server
        .world()
        .get::<PlayerFileState>(arena.alice_player)
        .unwrap()
        .food_exhaustion_level;
    assert!(
        (nearby_before_hp - nearby_after_hp - 1.0).abs() < 1.0E-4,
        "sweep hit deals (1 + 0 * A) * 1.0 = 1.0 damage: {nearby_before_hp} -> {nearby_after_hp}"
    );
    assert!(
        (after_exh - before_exh - 0.1).abs() < 1.0E-5,
        "sweep hit and rejected next-tick attack must not add extra exhaustion: {before_exh} -> {after_exh}"
    );

    confirm_teleport_and_move(&mut arena, DVec3::new(0.0, 0.0, 0.5));
    assert!(
        arena
            .server
            .world()
            .get::<LastMove>(arena.alice_player)
            .unwrap()
            .horizontal_distance_sq()
            > 0.2
    );
    let nearby_fast_before = arena.health(nearby);
    let _ = arena.attack(primary, primary_id);
    assert_eq!(
        arena.health(nearby),
        nearby_fast_before,
        "fast horizontal move suppresses sweep attack"
    );

    arena.server.queue(arena.alice, &ServerboundClientTickEnd);
    let _ = arena.server.ticks_all(1);
    arena.server.queue(arena.alice, &ServerboundClientTickEnd);
    let _ = arena.server.ticks_all(1);
    assert_eq!(
        arena
            .server
            .world()
            .get::<LastMove>(arena.alice_player)
            .unwrap()
            .horizontal_distance_sq(),
        0.0,
        "client_tick_end without a move packet clears LastMove"
    );
}

fn primary_and_sweep_compose_knockback_and_stamp_same_hit_tick() {
    use mcrs_minecraft_engine_player_state::ClientOnGround;

    let mut arena = Arena::start_with(add_items);
    arena
        .server
        .set_game_mode(arena.alice_player, GameMode::Survival);
    arena
        .server
        .set_game_mode(arena.bob_player, GameMode::Survival);
    equip_iron_sword(&mut arena);
    let (primary, primary_id) =
        arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAiOnGround);
    let (shared, shared_id) = arena.summon_pig(DVec3::new(7.4, 64.0, 10.5), Summoned::NoAiOnGround);
    let _ = arena.server.ticks_all(6);
    arena
        .server
        .world()
        .get_mut::<ClientOnGround>(arena.alice_player)
        .unwrap()
        .0 = true;
    arena
        .server
        .world()
        .get_mut::<Transform>(arena.bob_player)
        .unwrap()
        .translation = DVec3::new(8.4, 64.0, 10.5);
    arena.server.world().trigger(AttributeEdit::instance(
        arena.bob_player,
        Attribute::AttackDamage,
        InstanceEdit::SetBase(0.5),
    ));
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
    let _ = arena.server.ticks_all(1);

    let primary_tick = arena
        .server
        .world()
        .get::<HitRecord>(primary)
        .unwrap()
        .state()
        .last()
        .expect("primary pig records hit")
        .tick;
    let shared_tick = arena
        .server
        .world()
        .get::<HitRecord>(shared)
        .unwrap()
        .state()
        .last()
        .expect("shared pig records sweep hit")
        .tick;
    assert_eq!(
        shared_tick, primary_tick,
        "sweep follow-up hit stamps the same hit_tick as primary hit"
    );

    let vel = arena
        .server
        .world()
        .get::<Body>(shared)
        .unwrap()
        .state()
        .velocity;
    assert!(
        vel.x < -0.1 && vel.x > -0.25 && vel.y > 0.25 && vel.y < 0.45 && vel.z > 0.3,
        "primary + sweep compose from primary-updated velocity instead of stale body velocity: {vel}"
    );
}

fn a_filter_cancels_a_sweep_hit_and_a_cancelled_primary_hit_has_no_sweep() {
    use mcrs_minecraft_engine_player_state::ClientOnGround;

    for (cancel_primary, cancel_nearby, lost) in
        [(false, false, 1.0), (false, true, 0.0), (true, false, 0.0)]
    {
        let mut arena = Arena::start_with(add_items);
        arena
            .server
            .set_game_mode(arena.alice_player, GameMode::Survival);
        equip_iron_sword(&mut arena);
        let (primary, id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
        let (nearby, _) = arena.summon_pig(DVec3::new(7.4, 64.0, 10.5), Summoned::NoAi);
        for (pig, cancel) in [(primary, cancel_primary), (nearby, cancel_nearby)] {
            if cancel {
                arena.server.world().entity_mut(pig).insert(Cancelled);
            }
        }
        let alice = arena.alice_player;
        (arena.server.world().get_mut::<ClientOnGround>(alice))
            .unwrap()
            .0 = true;
        let before = arena.health(nearby);

        let _ = arena.attack(primary, id);

        assert_eq!(
            before - arena.health(nearby),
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
        arena
            .server
            .set_game_mode(arena.alice_player, GameMode::Survival);
        equip_iron_sword(&mut arena);
        let (pig, id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
        let before = arena.health(pig);

        arena
            .server
            .queue(arena.alice, &ServerboundSetCarriedItem { slot });
        let _ = arena.server.ticks_all(1);
        let _ = arena.attack(pig, id);

        let taken = before - arena.health(pig);
        assert!(
            (taken - lost).abs() < 1.0E-4,
            "slot {slot}: {taken} != {lost}"
        );
    }
}

fn atk_ord_001_an_attack_reads_the_move_and_the_slot_of_the_packets_before_it() {
    use mcrs_minecraft_engine_player_state::{ClientOnGround, PlayerFileState};
    use mcrs_minecraft_protocol_serverbound::MoveFlags;
    use mcrs_minecraft_protocol_serverbound::serverbound::{
        ServerboundMovePlayerStatusOnly, ServerboundSetCarriedItem,
    };

    for (slot, swept) in [(0, 1.0), (1, 0.0)] {
        let mut arena = Arena::start_with(add_items);
        arena
            .server
            .set_game_mode(arena.alice_player, GameMode::Survival);
        equip_iron_sword(&mut arena);
        confirm_teleport_and_move(&mut arena, DVec3::ZERO);
        let (primary, id) = arena.summon_pig(DVec3::new(6.5, 64.0, 10.5), Summoned::NoAi);
        let (nearby, _) = arena.summon_pig(DVec3::new(7.4, 64.0, 10.5), Summoned::NoAi);
        let alice = arena.alice_player;
        let world = arena.server.world();
        world.get_mut::<ClientOnGround>(alice).unwrap().0 = false;
        world
            .get_mut::<PlayerFileState>(alice)
            .unwrap()
            .fall_distance = 1.5;
        let before = [arena.health(primary), arena.health(nearby)];

        arena
            .server
            .queue(arena.alice, &ServerboundSetCarriedItem { slot });
        arena.server.queue(
            arena.alice,
            &ServerboundMovePlayerStatusOnly {
                flags: MoveFlags::new().with_on_ground(true),
            },
        );
        let _ = arena.attack(primary, id);

        assert_eq!(
            [
                before[0] - arena.health(primary),
                before[1] - arena.health(nearby)
            ],
            [1.0, swept],
            "slot {slot}: the landing stops the critical attack and the slot selects the sweep"
        );
    }
}

fn add_enchanted_fighters(app: &mut App) {
    app.insert_resource(test_item_table());
    app.add_plugins((
        VanillaBlocksPlugin::default(),
        VanillaItemEntityPlugin,
        InventoryPersistencePlugin,
        EnchantmentEffectsPlugin,
    ));
}

fn equip_enchanted(
    arena: &mut Arena,
    player: Entity,
    item: Item,
    slot: EquipmentSlot,
    enchantment: &str,
    level: u8,
) -> Entity {
    let world = arena.server.world();
    let registries = world.resource::<CurrentRegistries>();
    let kind = registries
        .id_of(Item::REGISTRY.location(), item.location())
        .expect("a vanilla item");
    let held = EnchantmentLevel {
        enchantment: registries
            .entries::<Enchantment>()
            .and_then(|entries| entries.by_name(ResourceLocation::read(enchantment).ok()?))
            .expect("a vanilla enchantment"),
        level: level.try_into().expect("a level above zero"),
    };
    let held = Enchantments::new(Box::leak(Box::new([held]))).expect("one level is sorted");
    let index = inventory_index(slot, 0).expect("a slot of a player");
    let stack = world
        .spawn((
            Kind(kind),
            Count::ONE,
            Patch::default(),
            InSlot::new_raw(player, index),
        ))
        .id();
    world.commands().entity(stack).set(held);
    world.flush();
    stack
}

fn add_thorns_fighters(app: &mut App) {
    add_enchanted_fighters(app);
    app.add_plugins(EnchantmentPlugin);
    app.add_dimension_plugin(MobEffectPlugin);
}

#[test]
fn ench_pst_001_and_ench_act_002_thorns_answers_an_attack_once_in_its_tick() {
    let mut arena = Arena::start_with(add_thorns_fighters);
    let (alice, bob) = (arena.alice_player, arena.bob_player);
    for player in [alice, bob] {
        arena.server.set_game_mode(player, GameMode::Survival);
    }
    let attacker_stack = equip_enchanted(
        &mut arena,
        alice,
        Item::IronSword,
        EquipmentSlot::OffHand,
        "minecraft:thorns",
        7,
    );
    let victim_stack = equip_enchanted(
        &mut arena,
        bob,
        Item::IronChestplate,
        EquipmentSlot::Chest,
        "minecraft:thorns",
        7,
    );
    let _ = arena.server.ticks_all(40);
    let session = arena.server.session_of(arena.bob).unwrap();
    let before = arena.health(alice);

    arena.server.queue(
        arena.alice,
        &ServerboundAttack {
            entity_id: VarInt(player_network_id(session)),
        },
    );
    let _ = arena.server.ticks_all(1);

    let lost = before - arena.health(alice);
    assert!((1.0..=5.0).contains(&lost), "{lost}");
    let world = arena.server.world();
    let worn = [victim_stack, attacker_stack].map(|stack| {
        Stacks::view_in(world, stack)
            .and_then(|view| Durability::of(&view))
            .map(Durability::damage)
    });
    assert_eq!(worn, [Some(2), Some(0)]);
}

#[test]
fn ench_wpn_002_and_ench_prt_001_enchantments_act_on_an_attack_of_a_player() {
    let mut arena = Arena::start_with(add_enchanted_fighters);
    let (alice, bob) = (arena.alice_player, arena.bob_player);
    for player in [alice, bob] {
        arena.server.set_game_mode(player, GameMode::Survival);
    }
    equip_enchanted(
        &mut arena,
        alice,
        Item::IronSword,
        EquipmentSlot::MainHand,
        "minecraft:sharpness",
        5,
    );
    for (item, slot) in [
        (Item::IronHelmet, EquipmentSlot::Head),
        (Item::IronChestplate, EquipmentSlot::Chest),
        (Item::IronLeggings, EquipmentSlot::Legs),
        (Item::IronBoots, EquipmentSlot::Feet),
    ] {
        equip_enchanted(&mut arena, bob, item, slot, "minecraft:protection", 4);
    }
    let _ = arena.server.ticks_all(40);
    let session = arena.server.session_of(arena.bob).unwrap();
    let before = arena.health(bob);

    let _ = arena.attack(bob, player_network_id(session));

    let lost = before - arena.health(bob);
    assert!((lost - 1.44).abs() < 1.0E-4, "{lost}");
}
