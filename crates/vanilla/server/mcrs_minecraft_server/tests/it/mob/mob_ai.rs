use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use bevy_time::TimeUpdateStrategy;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_host::WorldClockHostPlugin;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::{MobAiPlugin, MobAiState};
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_mob_ai::{AiRules, GoalWorld, MobAi, PlayerRows, Turn};
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_server::VanillaEntityPhysicsPlugin;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_mob_ai::{PigGoals, VanillaAi, VanillaMobAiPlugin};

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::mob::mob_replication::mob_entities;

const OPERATOR: Uuid = Uuid::from_u128(1);
const PANIC: usize = 0;

fn start() -> (PlayServer, Entity) {
    start_with(|_| {})
}

fn start_with(first_ai: fn(&mut bevy_app::App)) -> (PlayServer, Entity) {
    let mut app = host_app::make_host_app();
    app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    app.add_plugins(WorldClockPlugin);
    app.insert_resource(AdvanceTime(false));
    app.add_plugins(WorldClockHostPlugin);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(VanillaEntityPhysicsPlugin);
    first_ai(&mut app);
    app.add_plugins(VanillaMobAiPlugin);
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
        .map(|mob| mob.body.position)
        .collect()
}

fn pig_panics(ai: &VanillaAi) -> bool {
    let selector = match ai {
        VanillaAi::Pig(goals) => goals.selector(),
        VanillaAi::Cow(goals) => goals.selector(),
        VanillaAi::Sheep(goals) => goals.selector(),
        VanillaAi::Chicken(goals) => goals.selector(),
    };
    selector.is_running(PANIC)
}

fn any_pig_panics(server: &mut PlayServer) -> bool {
    let world = server.world();
    world
        .query::<&MobAiState<VanillaAi>>()
        .iter(world)
        .any(|ai| pig_panics(&ai.0))
}

fn horizontal_distance(from: DVec3, to: DVec3) -> f64 {
    (to - from).with_y(0.0).length()
}

#[test]
fn pigs_near_a_player_stroll_on_the_floor() {
    let (mut server, operator) = start();
    for x in [3, 6, 9, 12] {
        run(
            &mut server,
            operator,
            &format!("summon minecraft:pig {x} 64 4"),
        );
    }
    server.ticks(operator, 40);
    let rested = pig_positions(&mut server);
    assert_eq!(rested.len(), 4, "four pigs stand on the floor");

    server.ticks(operator, 1200);

    let walked = pig_positions(&mut server);
    let farthest = rested
        .iter()
        .zip(&walked)
        .map(|(from, to)| horizontal_distance(*from, *to))
        .fold(0.0, f64::max);
    assert!(
        farthest > 1.5,
        "a pig strolls away from where it landed: {rested:?} to {walked:?}"
    );
}

#[test]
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
            .map(|mob| mob.body.velocity)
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
    let animals: [(&str, &EntityTypeData); 3] = [
        ("cow", &EntityTypeData::COW),
        ("sheep", &EntityTypeData::SHEEP),
        ("chicken", &EntityTypeData::CHICKEN),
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
            .map(|mob| (mob.id, mob.entity_type, mob.body.position))
            .collect::<Vec<_>>()
    };
    let rested = positions(&mut server);
    for (_, kind) in animals {
        let count = rested
            .iter()
            .filter(|(_, entity_type, _)| *entity_type == kind.entity_type)
            .count();
        assert_eq!(
            count, 3,
            "{:?}: three summons make three mobs",
            kind.entity_type
        );
    }
    let world = server.world();
    let mut with_ai = 0;
    for (&entity_type, ai) in world
        .query_filtered::<(&EntityType, &MobAiState<VanillaAi>), With<Mob>>()
        .iter(world)
    {
        let kind = EntityTypeData::of(entity_type);
        let expected = match &ai.0 {
            VanillaAi::Pig(_) => &EntityTypeData::PIG,
            VanillaAi::Cow(_) => &EntityTypeData::COW,
            VanillaAi::Sheep(_) => &EntityTypeData::SHEEP,
            VanillaAi::Chicken(_) => &EntityTypeData::CHICKEN,
        };
        assert_eq!(
            kind,
            Some(expected),
            "the AI of a mob is the AI of its type"
        );
        with_ai += 1;
    }
    assert_eq!(with_ai, 9, "each animal has an AI");

    server.ticks(operator, 1200);

    let walked = positions(&mut server);
    for (_, kind) in animals {
        let farthest = rested
            .iter()
            .zip(&walked)
            .filter(|((_, entity_type, _), _)| *entity_type == kind.entity_type)
            .map(|((_, _, from), (_, _, to))| horizontal_distance(*from, *to))
            .fold(0.0, f64::max);
        assert!(
            farthest > 1.5,
            "{:?}: an animal strolls away from where it landed",
            kind.entity_type
        );
    }
}

#[derive(Clone, Default)]
struct IdleWatch {
    goals: PigGoals,
    idle_times: Vec<u32>,
}

impl MobAi for IdleWatch {
    fn rules(&self) -> &'static AiRules {
        self.goals.rules()
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        self.goals.evaluate(turn, intents);
        self.idle_times.push(turn.view.idle_time);
    }
}

fn idle_watch(kind: &'static EntityTypeData) -> Option<IdleWatch> {
    (kind.entity_type == EntityType::Pig).then(IdleWatch::default)
}

fn add_idle_watch(app: &mut bevy_app::App) {
    app.add_dimension_plugin(MobAiPlugin::new(idle_watch, PANIC_CAUSES));
}

#[test]
fn pld_dth_006_a_player_without_health_resets_no_idle_time_of_a_pig() {
    for (health, resets) in [(20.0, true), (0.0, false)] {
        let (mut server, operator) = start_with(add_idle_watch);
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
            .query::<&MobAiState<IdleWatch>>()
            .iter(world)
            .map(|ai| ai.0.idle_times.clone())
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
