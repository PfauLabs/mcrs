use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::LeftHanded;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_health::InitialHealth;
use mcrs_minecraft_engine_health::spawn_health;
use mcrs_minecraft_engine_host::WorldClockHostPlugin;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::{PathOrder, PathTarget, Progress};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::ClientboundGamePacket;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::MOB_FLAGS;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_server::VanillaEntityPhysicsPlugin;
use mcrs_minecraft_server::VanillaMobsPlugins;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_mob_goals::FLOAT;
use mcrs_minecraft_vanilla_mob_goals::PANIC;
use mcrs_minecraft_vanilla_mobs::FarmAnimalGoals;
use mcrs_minecraft_wire::Bounded;
use mcrs_voxel::BlockPos;

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, PlayServer};
use crate::mob::mob_replication::mobs_in;
use crate::mob::pets::{HaltPlugin, Halted, Pet, PetPlugin};
use crate::mob::pig_watch::{PigWatch, add_pig_watch};
use crate::packet_viewer::PacketViewer;

const OPERATOR: Uuid = Uuid::from_u128(1);

fn start() -> (PlayServer, Entity) {
    start_with(|_| {})
}

pub(super) fn start_with(first_ai: fn(&mut bevy_app::App)) -> (PlayServer, Entity) {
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
    queue_stone_column(&server, 0, 0);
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

fn pig_positions(world: &mut World) -> Vec<DVec3> {
    mobs_in(world)
        .iter()
        .map(|mob| mob.state.position)
        .collect()
}

fn pig_velocities(world: &mut World) -> Vec<DVec3> {
    mobs_in(world)
        .iter()
        .map(|mob| mob.state.velocity)
        .collect()
}

fn any_pig_panics(world: &mut World) -> bool {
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
    let (_, rested) = server.ticks_to(operator, 300, pig_positions);
    let (_, later) = server.ticks_to(operator, 40, pig_positions);
    assert_eq!(
        later, rested,
        "a pig that no player watches stops its strolls"
    );

    run(
        &mut server,
        operator,
        "damage @e[type=minecraft:pig,limit=1] 0 minecraft:cactus",
    );
    let mut panicked = false;
    for _ in 0..10 {
        panicked |= server.ticks_to(operator, 1, any_pig_panics).1;
    }
    assert!(panicked, "the hit starts the panic within 10 ticks");
    let (_, ran) = server.ticks_to(operator, 40, pig_positions);
    assert!(
        horizontal_distance(rested[0], ran[0]) > 0.5,
        "the panicking pig runs: {rested:?} to {ran:?}"
    );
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
    let (_, rested) = server.ticks_to(operator, 300, pig_positions);
    assert_eq!(rested.len(), 1, "the summon accepts PersistenceRequired");
    let (_, (later, resting)) = server.ticks_to(operator, 40, |world| {
        (pig_positions(world), pig_velocities(world))
    });
    assert_eq!(later, rested, "the spectator resets no idle time");
    run(&mut server, operator, HIT);
    let (_, hit) = server.ticks_to(operator, 1, pig_velocities);
    assert_eq!(hit, resting, "a drown hit gives no push");

    let mut farthest: f64 = 0.0;
    for round in 0..10 {
        if round > 0 {
            run(&mut server, operator, HIT);
        }
        let mut now = Vec::new();
        for _ in 0..80 {
            let (_, (panics, positions)) = server.ticks_to(operator, 1, |world| {
                (any_pig_panics(world), pig_positions(world))
            });
            assert!(!panics, "drown is not a panic cause");
            now = positions;
        }
        farthest = farthest.max(horizontal_distance(rested[0], now[0]));
    }
    assert!(farthest > 0.5, "the hits make the pig stroll again");
}

fn kinds_and_positions(world: &mut World) -> Vec<(EntityId, EntityType, DVec3)> {
    mobs_in(world)
        .iter()
        .map(|mob| (mob.id, mob.entity_type, mob.state.position))
        .collect()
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
    let (_, (rested, speeds, maluses)) = server.ticks_to(operator, 40, |world| {
        let rested = kinds_and_positions(world);
        let speeds: Vec<(EntityType, f32)> = world
            .query_filtered::<(&EntityType, &MobAiState<FarmAnimalGoals>), With<Mob>>()
            .iter(world)
            .map(|(&entity_type, ai)| (entity_type, ai.0.panic_speed))
            .collect();
        let maluses: Vec<(EntityType, f32, f32)> = world
            .query_filtered::<(&EntityType, &MalusTable), With<Mob>>()
            .iter(world)
            .map(|(&entity_type, costs)| {
                let (fire, water) = (costs.get(PathType::Fire), costs.get(PathType::Water));
                (entity_type, fire, water)
            })
            .collect();
        (rested, speeds, maluses)
    });
    for (_, kind) in animals {
        let count = rested
            .iter()
            .filter(|(_, entity_type, _)| *entity_type == kind)
            .count();
        assert_eq!(count, 3, "{kind:?}: three summons make three mobs");
    }
    for &(entity_type, panic_speed) in &speeds {
        let expected = match entity_type {
            EntityType::Pig | EntityType::Sheep => Some(1.25),
            EntityType::Cow => Some(2.0),
            EntityType::Chicken => Some(1.4),
            _ => None,
        };
        assert_eq!(
            Some(panic_speed),
            expected,
            "the AI of a mob is the AI of its type"
        );
    }
    assert_eq!(speeds.len(), 9, "each animal has an AI");
    let mut crosses_water = Vec::new();
    for (entity_type, fire, water) in maluses {
        assert!(fire < 0.0, "{entity_type:?}");
        if water == 0.0 {
            crosses_water.push(entity_type);
        }
    }
    assert_eq!(crosses_water, [EntityType::Chicken; 3]);

    let (_, walked) = server.ticks_to(operator, 1200, kinds_and_positions);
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
        server.on_player(operator, move |world, player| {
            spawn_health(world.commands().entity(player), InitialHealth::new(health));
            world.flush();
        });
        let (_, watched) = server.ticks_to(operator, 40, |world| {
            world
                .query::<&MobAiState<PigWatch>>()
                .iter(world)
                .map(|ai| ai.0.turns.iter().map(|turn| turn.idle_time).collect())
                .collect::<Vec<Vec<u32>>>()
        });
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
    let (_, (pet, other, owner)) = server.ticks_to(operator, 6, |world| {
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
        (pet, other, owner)
    });
    let lead_to = |server: &mut PlayServer, x: f64| {
        server.at_tick_start(move |world| {
            world.get_mut::<Transform>(owner).unwrap().translation = DVec3::new(x, 64.0, 4.5);
        });
        let (_, led) = server.ticks_to(operator, 120, move |world| {
            let minds =
                [pet, other].map(|pig| world.get::<MobAiState<FarmAnimalGoals>>(pig).is_some());
            (world.get::<Transform>(pet).unwrap().translation, minds)
        });
        led
    };
    let (led, [pet_mind, other_mind]) = lead_to(&mut server, 13.5);
    assert!(led.x > 9.0, "the pet follows its owner: {led}");
    assert!(!pet_mind, "the plugin drives the pet");
    assert!(other_mind, "the other pig keeps its mind");
    server.at_tick_start(move |world| {
        world.entity_mut(pet).insert(Halted);
    });
    let (halted, _) = lead_to(&mut server, 2.5);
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
            nbt: "PersistenceRequired:1b,NoAI:1",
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
        let ordered = row.ordered;
        let (packets, (pig, order)) = server.ticks_to(operator, 10, move |world| {
            let pig = world
                .query_filtered::<Entity, With<Mob>>()
                .single(world)
                .expect("one pig");
            let order = ordered.then(|| {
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
            (pig, order)
        });
        flags.extend(mob_flags(&mut viewer, packets));
        let (packets, held) = server.ticks_to(operator, 10, move |world| {
            if ordered {
                world.entity_mut(pig).insert(NoAi(true));
            }
            pig_positions(world)
        });
        flags.extend(mob_flags(&mut viewer, packets));
        let (packets, still) = server.ticks_to(operator, 40, pig_positions);
        flags.extend(mob_flags(&mut viewer, packets));
        assert_eq!(still, held, "{}", row.nbt);
        server.at_tick_start(move |world| {
            world.entity_mut(pig).insert(NoAi(false));
        });
        let mut progress = None;
        let walked = (0..2400).any(|_| {
            let (packets, (positions, now)) = server.ticks_to(operator, 1, move |world| {
                let now = order.map(|order| {
                    let navigation = world.get::<Navigation>(pig).unwrap();
                    navigation.progress(order)
                });
                (pig_positions(world), now)
            });
            flags.extend(mob_flags(&mut viewer, packets));
            progress = now;
            horizontal_distance(held[0], positions[0]) > 1.0
        });
        assert!(walked, "{}: the pig walks again", row.nbt);
        if let Some(progress) = progress {
            assert_eq!(progress, Progress::Running, "{}", row.nbt);
        }
        assert_eq!(flags, row.flags, "{}", row.nbt);
    }
}

fn mob_heights(world: &mut World) -> Vec<(EntityType, Entity, f64)> {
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
    server.at_tick_start(|world| {
        for (uuid, entity_type, x) in [(2, EntityType::Pig, 7.5), (3, EntityType::Wolf, 9.5)] {
            world.spawn((
                Mob,
                entity_type,
                EntityUuid::from_u128(uuid),
                Transform::from_translation(DVec3::new(x, 68.0, x)),
            ));
        }
    });
    server.ticks(operator, 60);
    for tick in 0..200 {
        let (_, mobs) = server.ticks_to(operator, 1, mob_heights);
        assert!(
            mobs.len() == 2 && mobs.iter().all(|(.., y)| *y > 68.5),
            "tick {tick}: {mobs:?}"
        );
    }

    server.at_tick_start(|world| {
        let pig = mob_heights(world)[0].1;
        world.commands().entity(pig).remove_goal(FLOAT);
        world.flush();
    });
    let (_, mobs) = server.ticks_to(operator, 200, mob_heights);
    assert!(mobs[0].2 < 65.0 && mobs[1].2 > 68.5, "{mobs:?}");
}
