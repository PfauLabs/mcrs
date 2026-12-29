use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_data::LeftHanded;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_host::WorldClockHostPlugin;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::MobExtras;
use mcrs_minecraft_engine_mob::MobSpawnRequest;
use mcrs_minecraft_engine_mob::SpawnSetup;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_environment_damage::FireTicks;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::{PathOrder, PathTarget, Progress};
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::ClientboundGamePacket;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::MOB_FLAGS;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_server::VanillaEntityPhysicsPlugin;
use mcrs_minecraft_server::VanillaEnvironmentDamagePlugin;
use mcrs_minecraft_server::VanillaMobsPlugins;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_mob_goals::FLOAT;
use mcrs_minecraft_vanilla_mob_goals::PANIC;
use mcrs_minecraft_vanilla_mobs::FarmAnimalGoals;
use mcrs_voxel::BlockPos;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::mob::mob_replication::mob_entities;
use crate::mob::pets::{HaltPlugin, Halted, Pet, PetPlugin};
use crate::mob::pig_watch::{PigWatch, add_pig_watch};
use crate::packet_viewer::PacketViewer;

const OPERATOR: Uuid = Uuid::from_u128(1);

fn start() -> (PlayServer, Entity) {
    start_with(|_| {})
}

fn start_with(first_ai: fn(&mut bevy_app::App)) -> (PlayServer, Entity) {
    let mut app = host_app::make_host_app();
    app.add_plugins(WorldClockPlugin);
    app.insert_resource(AdvanceTime(false));
    app.add_plugins(WorldClockHostPlugin);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(VanillaEntityPhysicsPlugin);
    first_ai(&mut app);
    app.add_plugins(VanillaMobsPlugins);
    let mut server = PlayServer::start(app, &[(OPERATOR, 2)], 0);
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    (server, operator)
}

fn run(server: &mut PlayServer, operator: Entity, line: &str) {
    server.send(
        operator,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
    );
}

fn pig_positions(server: &mut PlayServer) -> Vec<DVec3> {
    mob_entities(server)
        .iter()
        .map(|mob| mob.state.position)
        .collect()
}

fn any_pig_panics(server: &mut PlayServer) -> bool {
    let world = server.world();
    world
        .query_filtered::<&MobGoals, With<MobAiState<FarmAnimalGoals>>>()
        .iter(world)
        .any(|goals| goals.is_running(PANIC))
}

fn horizontal_distance(from: DVec3, to: DVec3) -> f64 {
    (to - from).with_y(0.0).length()
}

#[test]
fn a_pig_reacts_to_a_hit_and_ignores_a_dead_player() {
    a_cactus_hit_makes_a_resting_pig_panic_and_run();
    pld_dth_006_a_player_without_health_resets_no_idle_time_of_a_pig();
}

fn a_cactus_hit_makes_a_resting_pig_panic_and_run() {
    let (mut server, operator) = start();
    run(&mut server, operator, "gamemode spectator");
    run(&mut server, operator, "summon minecraft:pig 8 64 8");
    server.ticks(operator, 300);
    let rested = pig_positions(&mut server);
    server.ticks(operator, 40);
    assert_eq!(
        pig_positions(&mut server),
        rested,
        "a pig that no player watches stops its strolls"
    );

    run(
        &mut server,
        operator,
        "damage @e[type=minecraft:pig,limit=1] 0 minecraft:cactus",
    );
    let mut panicked = false;
    for _ in 0..10 {
        server.ticks(operator, 1);
        panicked |= any_pig_panics(&mut server);
    }
    assert!(panicked, "the hit starts the panic within 10 ticks");
    server.ticks(operator, 40);
    let ran = pig_positions(&mut server);
    assert!(
        horizontal_distance(rested[0], ran[0]) > 0.5,
        "the panicking pig runs: {rested:?} to {ran:?}"
    );
}

#[test]
fn a_burning_pig_runs_to_the_water_that_it_sees() {
    let (mut server, operator) = start_with(|app| {
        app.add_plugins(VanillaEnvironmentDamagePlugin);
    });
    run(&mut server, operator, "summon minecraft:pig 8 64 8");
    run(
        &mut server,
        operator,
        "fill 11 64 8 11 64 8 minecraft:water",
    );
    server.ticks(operator, 40);
    let [pig] = &mob_entities(&mut server)[..] else {
        panic!("one pig is in the world");
    };
    let pig = pig.entity;
    server.world().entity_mut(pig).insert(FireTicks::new(600));

    server.ticks(operator, 40);

    let at = BlockPos::from(pig_positions(&mut server)[0]);
    assert_eq!(at, BlockPos::new(10, 64, 8));
}

#[test]
fn a_drown_hit_each_80_ticks_keeps_a_pig_strolling_without_a_panic() {
    const HIT: &str = "execute as @e[type=minecraft:pig] run damage @s 0 minecraft:drown";
    let (mut server, operator) = start();
    run(&mut server, operator, "gamemode spectator");
    run(
        &mut server,
        operator,
        "summon minecraft:pig 8 64 8 {PersistenceRequired:1b}",
    );
    server.ticks(operator, 300);
    let rested = pig_positions(&mut server);
    assert_eq!(rested.len(), 1, "the summon accepts PersistenceRequired");
    server.ticks(operator, 40);
    assert_eq!(
        pig_positions(&mut server),
        rested,
        "the spectator resets no idle time"
    );
    let velocity = |server: &mut PlayServer| {
        mob_entities(server)
            .iter()
            .map(|mob| mob.state.velocity)
            .collect::<Vec<DVec3>>()
    };
    let resting = velocity(&mut server);
    run(&mut server, operator, HIT);
    server.ticks(operator, 1);
    assert_eq!(velocity(&mut server), resting, "a drown hit gives no push");

    let mut farthest: f64 = 0.0;
    for round in 0..10 {
        if round > 0 {
            run(&mut server, operator, HIT);
        }
        for _ in 0..80 {
            server.ticks(operator, 1);
            assert!(!any_pig_panics(&mut server), "drown is not a panic cause");
        }
        let now = pig_positions(&mut server);
        farthest = farthest.max(horizontal_distance(rested[0], now[0]));
    }
    assert!(farthest > 0.5, "the hits make the pig stroll again");
}

#[test]
fn summoned_cows_sheep_and_chickens_get_their_ai_and_stroll() {
    let animals: [(&str, EntityType); 3] = [
        ("cow", EntityType::Cow),
        ("sheep", EntityType::Sheep),
        ("chicken", EntityType::Chicken),
    ];
    let (mut server, operator) = start();
    for (row, (name, _)) in animals.iter().enumerate() {
        for x in [3, 7, 11] {
            let z = 3 + 5 * row;
            run(
                &mut server,
                operator,
                &format!("summon minecraft:{name} {x} 64 {z}"),
            );
        }
    }
    server.ticks(operator, 40);
    let positions = |server: &mut PlayServer| {
        mob_entities(server)
            .iter()
            .map(|mob| (mob.id, mob.entity_type, mob.state.position))
            .collect::<Vec<_>>()
    };
    let rested = positions(&mut server);
    for (_, kind) in animals {
        let count = rested
            .iter()
            .filter(|(_, entity_type, _)| *entity_type == kind)
            .count();
        assert_eq!(count, 3, "{kind:?}: three summons make three mobs");
    }
    let world = server.world();
    let mut with_ai = 0;
    for (&entity_type, ai) in world
        .query_filtered::<(&EntityType, &MobAiState<FarmAnimalGoals>), With<Mob>>()
        .iter(world)
    {
        let expected = match entity_type {
            EntityType::Pig | EntityType::Sheep => Some(1.25),
            EntityType::Cow => Some(2.0),
            EntityType::Chicken => Some(1.4),
            _ => None,
        };
        assert_eq!(
            Some(ai.0.panic_speed),
            expected,
            "the AI of a mob is the AI of its type"
        );
        with_ai += 1;
    }
    assert_eq!(with_ai, 9, "each animal has an AI");
    let mut crosses_water = Vec::new();
    for (&entity_type, costs) in world
        .query_filtered::<(&EntityType, &MalusTable), With<Mob>>()
        .iter(world)
    {
        assert!(costs.get(PathType::Fire) < 0.0, "{entity_type:?}");
        if costs.get(PathType::Water) == 0.0 {
            crosses_water.push(entity_type);
        }
    }
    assert_eq!(crosses_water, [EntityType::Chicken; 3]);

    server.ticks(operator, 1200);

    let walked = positions(&mut server);
    for (_, kind) in animals {
        let farthest = rested
            .iter()
            .zip(&walked)
            .filter(|((_, entity_type, _), _)| *entity_type == kind)
            .map(|((_, _, from), (_, _, to))| horizontal_distance(*from, *to))
            .fold(0.0, f64::max);
        assert!(
            farthest > 1.5,
            "{kind:?}: an animal strolls away from where it landed"
        );
    }
}

fn pld_dth_006_a_player_without_health_resets_no_idle_time_of_a_pig() {
    for (health, resets) in [(20.0, true), (0.0, false)] {
        let (mut server, operator) = start_with(add_pig_watch);
        run(
            &mut server,
            operator,
            "summon minecraft:pig 8 64 8 {PersistenceRequired:1b}",
        );
        let player = server.player(operator);
        let world = server.world();
        spawn_health(world.commands().entity(player), InitialHealth::new(health));
        world.flush();
        server.ticks(operator, 40);
        let world = server.world();
        let watched: Vec<Vec<u32>> = world
            .query::<&MobAiState<PigWatch>>()
            .iter(world)
            .map(|ai| ai.0.turns.iter().map(|turn| turn.idle_time).collect())
            .collect();
        let [idle] = watched.as_slice() else {
            panic!("health {health}: the pig has an AI: {watched:?}");
        };
        assert!(
            !idle.is_empty(),
            "health {health}: the AI of the pig evaluates"
        );
        assert_eq!(
            idle.iter().all(|idle| *idle == 0),
            resets,
            "health {health}: idle time {idle:?}"
        );
    }
}

#[test]
fn ord_009_a_plugin_leads_one_pig_and_another_plugin_stops_it() {
    let (mut server, operator) = start_with(|app| {
        app.add_dimension_plugin(PetPlugin)
            .add_dimension_plugin(HaltPlugin);
    });
    run(&mut server, operator, "gamemode spectator");
    for z in [4, 12] {
        run(
            &mut server,
            operator,
            &format!("summon minecraft:pig 2 64 {z} {{PersistenceRequired:1b}}"),
        );
    }
    server.ticks(operator, 6);
    let world = server.world();
    let mut pigs = world.query_filtered::<(Entity, &Transform), With<Mob>>();
    let mut pigs: Vec<(Entity, DVec3)> = pigs
        .iter(world)
        .map(|(pig, transform)| (pig, transform.translation))
        .collect();
    pigs.sort_by(|(_, a), (_, b)| a.z.total_cmp(&b.z));
    let [(pet, _), (other, _)] = pigs[..] else {
        panic!("two pigs: {pigs:?}");
    };
    let owner = world
        .query_filtered::<Entity, With<Player>>()
        .single(world)
        .expect("one player");
    world.entity_mut(pet).insert(Pet { owner, rest: 0 });
    let lead_to = |server: &mut PlayServer, x: f64| {
        let world = server.world();
        world.get_mut::<Transform>(owner).unwrap().translation = DVec3::new(x, 64.0, 4.5);
        server.ticks(operator, 120);
        let world = server.world();
        world.get::<Transform>(pet).unwrap().translation
    };
    let led = lead_to(&mut server, 13.5);
    assert!(led.x > 9.0, "the pet follows its owner: {led}");
    let mind = |server: &mut PlayServer, pig: Entity| {
        let world = server.world();
        world.get::<MobAiState<FarmAnimalGoals>>(pig).is_some()
    };
    assert!(!mind(&mut server, pet), "the plugin drives the pet");
    assert!(mind(&mut server, other), "the other pig keeps its mind");
    server.world().entity_mut(pet).insert(Halted);
    let halted = lead_to(&mut server, 2.5);
    assert!(
        horizontal_distance(led, halted) < 0.5,
        "the other plugin stops the pet: {led} to {halted}"
    );
}

fn mob_flags(viewer: &mut PacketViewer, payloads: Vec<PacketPayload>) -> Vec<i8> {
    let mut flags = Vec::new();
    let replicated = payloads
        .into_iter()
        .filter(|data| matches!(data, PacketPayload::Replication(_)));
    viewer.receive(replicated, |packet| {
        if let ClientboundGamePacket::ClientboundSetEntityData(data) = packet {
            flags.extend(
                data.metadata
                    .0
                    .iter()
                    .filter_map(|entry| match entry.value {
                        MetaDataValue::Byte(byte) if entry.index == MOB_FLAGS => Some(byte),
                        _ => None,
                    }),
            );
        }
    });
    flags
}

#[test]
fn ord_016_a_mob_keeps_its_order_without_ai_and_moves_when_the_ai_returns() {
    struct Row {
        nbt: &'static str,
        ordered: bool,
        flags: &'static [i8],
    }
    let rows = [
        Row {
            nbt: "PersistenceRequired:1b",
            ordered: true,
            flags: &[2, 3, 2],
        },
        Row {
            nbt: "PersistenceRequired:1b,NoAI:1b",
            ordered: false,
            flags: &[1, 0],
        },
    ];
    for row in rows {
        let (mut server, operator) = start();
        let mut viewer = PacketViewer::new();
        let mut flags = Vec::new();
        let line = format!("summon minecraft:pig 2 64 4 {{{}}}", row.nbt);
        let command = ServerboundChatCommand {
            command: Bounded(&line),
        };
        flags.extend(mob_flags(&mut viewer, server.send(operator, &command)));
        flags.extend(mob_flags(&mut viewer, server.ticks(operator, 10)));
        let world = server.world();
        let pig = world
            .query_filtered::<Entity, With<Mob>>()
            .single(world)
            .expect("one pig");
        let order = row.ordered.then(|| {
            world
                .commands()
                .entity(pig)
                .clear_mind()
                .insert(LeftHanded(true));
            world.flush();
            let goal = PathTarget::Block(BlockPos::new(13, 64, 4));
            world
                .get_mut::<Navigation>(pig)
                .expect("the pig can walk")
                .go(PathOrder::to(goal))
        });
        flags.extend(mob_flags(&mut viewer, server.ticks(operator, 10)));
        if row.ordered {
            server.world().entity_mut(pig).insert(NoAi(true));
        }
        let held = pig_positions(&mut server);
        flags.extend(mob_flags(&mut viewer, server.ticks(operator, 40)));
        assert_eq!(pig_positions(&mut server), held, "{}", row.nbt);
        server.world().entity_mut(pig).insert(NoAi(false));
        let walked = (0..2400).any(|_| {
            flags.extend(mob_flags(&mut viewer, server.ticks(operator, 1)));
            horizontal_distance(held[0], pig_positions(&mut server)[0]) > 1.0
        });
        assert!(walked, "{}: the pig walks again", row.nbt);
        if let Some(order) = order {
            let navigation = server.world().get::<Navigation>(pig).unwrap();
            assert_eq!(navigation.progress(order), Progress::Running, "{}", row.nbt);
        }
        assert_eq!(flags, row.flags, "{}", row.nbt);
    }
}

fn mob_heights(server: &mut PlayServer) -> Vec<(EntityType, Entity, f64)> {
    let world = server.world();
    let mut mobs: Vec<_> = world
        .query_filtered::<(&EntityType, Entity, &Transform), With<Mob>>()
        .iter(world)
        .map(|(kind, mob, transform)| (*kind, mob, transform.translation.y))
        .collect();
    mobs.sort_by_key(|(kind, ..)| *kind != EntityType::Pig);
    mobs
}

#[test]
fn a_mob_stays_at_the_surface_of_deep_water_only_with_the_float_goal() {
    let (mut server, operator) = start();
    run(&mut server, operator, "gamemode spectator");
    run(
        &mut server,
        operator,
        "fill 4 64 4 12 69 12 minecraft:stone",
    );
    run(
        &mut server,
        operator,
        "fill 5 64 5 11 69 11 minecraft:water",
    );
    server.ticks(operator, 2);
    for (uuid, entity_type, x) in [(2, EntityType::Pig, 7.5), (3, EntityType::Wolf, 9.5)] {
        server.world().write_message(MobSpawnRequest {
            entity_type,
            position: DVec3::new(x, 68.0, x),
            uuid,
            setup: SpawnSetup::None,
            extras: MobExtras::default(),
        });
    }
    server.ticks(operator, 60);
    for tick in 0..200 {
        server.ticks(operator, 1);
        let mobs = mob_heights(&mut server);
        assert!(
            mobs.len() == 2 && mobs.iter().all(|(.., y)| *y > 68.5),
            "tick {tick}: {mobs:?}"
        );
    }

    let pig = mob_heights(&mut server)[0].1;
    let world = server.world();
    world.commands().entity(pig).remove_goal(FLOAT);
    world.flush();
    server.ticks(operator, 200);
    let mobs = mob_heights(&mut server);
    assert!(mobs[0].2 < 65.0 && mobs[1].2 > 68.5, "{mobs:?}");
}
