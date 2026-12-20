use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_server::{VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin};
use mcrs_minecraft_text::{Color, TextContent};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::chats;

const OPERATOR: Uuid = Uuid::from_u128(1);
const VICTIM: Uuid = Uuid::from_u128(2);
const PIG: &str = "00000009-0000-0009-0000-000900000009";

fn start() -> PlayServer {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaRespawnPlugin::default(),
    ));
    let mut server = PlayServer::start(app, &[(OPERATOR, 4), (VICTIM, 4)], 0);
    load_stone_column(&mut server);
    server
}

fn in_one_tick(server: &mut PlayServer, anchor: Entity, lines: &[&str]) -> Vec<(String, bool)> {
    for line in lines {
        server.queue(
            anchor,
            &ServerboundChatCommand {
                command: Bounded(line),
            },
        );
    }
    chats(&server.ticks(anchor, 2))
        .into_iter()
        .map(|reply| {
            let shown = match (&reply.content, reply.extra.as_slice()) {
                (TextContent::Text { text }, [failure]) if text.is_empty() => failure,
                _ => &reply,
            };
            let TextContent::Translate { translate, .. } = &shown.content else {
                panic!("a translated answer: {reply:?}");
            };
            (translate.to_string(), reply.style.color == Some(Color::RED))
        })
        .collect()
}

#[test]
fn each_hit_of_a_command_applies_before_the_next_command_of_the_tick() {
    let mut server = start();
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    in_one_tick(
        &mut server,
        operator,
        &["summon minecraft:pig 4 64 4 {NoAI:1b,UUID:[I;9,9,9,9]}"],
    );
    server.ticks(operator, 2);
    let lines = [
        format!("damage {PIG} 1 minecraft:cactus"),
        format!("damage {PIG} 1 minecraft:cactus"),
        format!("damage {PIG} 3 minecraft:cactus"),
        format!("damage {PIG} 20 minecraft:cactus"),
        format!("damage {PIG} 1 minecraft:cactus"),
        "damage @e[type=minecraft:pig,limit=1] 1 minecraft:cactus".to_owned(),
    ];
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let answers = in_one_tick(&mut server, operator, &lines);
    let expected = [
        ("commands.damage.success", false),
        ("commands.damage.invulnerable", true),
        ("commands.damage.success", false),
        ("commands.damage.success", false),
        ("commands.damage.invulnerable", true),
        ("argument.entity.notfound.entity", true),
    ]
    .map(|(key, failed)| (key.to_owned(), failed));
    assert_eq!(answers, expected);
    let world = server.world();
    let health: Vec<f32> = world
        .query_filtered::<&Health, With<Mob>>()
        .iter(world)
        .map(|health| health.state().health)
        .collect();
    assert_eq!(health, [0.0], "the fourth hit kills the pig");
}

#[test]
fn a_player_that_a_command_kills_is_not_selected_by_the_next_command() {
    let mut server = start();
    let (operator, _) = server.join(OPERATOR, "op");
    let (victim, _) = server.join(VICTIM, "Victim");
    server.ticks(operator, 5);
    let player = server.player(victim);
    let before = *server.world().get::<Transform>(player).unwrap();
    let answers = in_one_tick(&mut server, operator, &["kill Victim", "tp Victim ~ ~10 ~"]);
    assert_eq!(
        answers,
        [
            ("commands.kill.success.single".to_owned(), false),
            ("argument.entity.notfound.entity".to_owned(), true),
        ]
    );
    assert_eq!(
        *server.world().get::<Transform>(player).unwrap(),
        before,
        "the dead player stays in place"
    );
}

#[test]
fn a_hit_reads_the_game_mode_that_an_earlier_command_of_the_tick_set() {
    for (before, after, answer, health) in [
        (
            "survival",
            "creative",
            ("commands.damage.invulnerable", true),
            20.0,
        ),
        (
            "creative",
            "survival",
            ("commands.damage.success", false),
            15.0,
        ),
    ] {
        let mut server = start();
        let (operator, _) = server.join(OPERATOR, "op");
        let (victim, _) = server.join(VICTIM, "Victim");
        server.ticks(operator, 5);
        in_one_tick(
            &mut server,
            operator,
            &[&format!("gamemode {before} Victim")],
        );
        let switch = format!("gamemode {after} Victim");
        let answers = in_one_tick(&mut server, operator, &[&switch, "damage Victim 5"]);
        let player = server.player(victim);
        assert_eq!(
            (
                answers.last().cloned(),
                server
                    .world()
                    .get::<Health>(player)
                    .map(|health| health.state().health),
            ),
            (Some((answer.0.to_owned(), answer.1)), Some(health)),
            "{before} to {after}: the hit in the same tick sees the new game mode"
        );
    }
}

#[test]
fn a_hit_after_a_lower_max_health_in_the_same_tick_settles_against_the_new_maximum() {
    let mut server = start();
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    in_one_tick(
        &mut server,
        operator,
        &["summon minecraft:pig 4 64 4 {NoAI:1b,UUID:[I;9,9,9,9]}"],
    );
    server.ticks(operator, 2);
    let lower = format!("attribute {PIG} minecraft:max_health base set 2");
    let hit = format!("damage {PIG} 2 minecraft:cactus");
    let answers = in_one_tick(&mut server, operator, &[&lower, &hit]);
    assert_eq!(
        answers.last(),
        Some(&("commands.damage.success".to_owned(), false))
    );
    let world = server.world();
    let health: Vec<f32> = world
        .query_filtered::<&Health, With<Mob>>()
        .iter(world)
        .map(|health| health.state().health)
        .collect();
    assert_eq!(health, [0.0], "the hit takes the 2 health that remain");
}
