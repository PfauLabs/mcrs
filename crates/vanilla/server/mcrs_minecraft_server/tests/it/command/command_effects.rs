use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::EntityTeleportChange;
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
const LOWERED_PIG: &str = "00000008-0000-0008-0000-000800000008";
const SECOND: Uuid = Uuid::from_u128(3);
const THIRD: Uuid = Uuid::from_u128(4);

fn start() -> PlayServer {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaRespawnPlugin::default(),
    ));
    let mut server = PlayServer::start(
        app,
        &[(OPERATOR, 4), (VICTIM, 4), (SECOND, 4), (THIRD, 4)],
        0,
    );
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
            let shown = crate::support::unwrapped(&reply);
            let TextContent::Translate { translate, .. } = &shown.content else {
                panic!("a translated answer: {reply:?}");
            };
            (translate.to_string(), reply.style.color == Some(Color::RED))
        })
        .collect()
}

#[test]
fn a_command_sees_the_effects_of_the_commands_before_it_in_the_tick() {
    let mut server = start();
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    each_hit_applies_before_the_next_command(&mut server, operator);
    server.ticks(operator, 25);
    a_hit_settles_against_the_lower_maximum(&mut server, operator);
    a_killed_player_is_not_selected(&mut server, operator);
    a_hit_reads_the_new_game_mode(&mut server, operator);
}

fn each_hit_applies_before_the_next_command(server: &mut PlayServer, operator: Entity) {
    in_one_tick(
        server,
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
    let answers = in_one_tick(server, operator, &lines);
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
fn a_cancelled_teleport_is_not_reported_as_a_success() {
    let mut server = start();
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    in_one_tick(
        &mut server,
        operator,
        &["summon minecraft:pig 4 64 4 {NoAI:1b,UUID:[I;9,9,9,9]}"],
    );
    server.ticks(operator, 2);
    server
        .world()
        .add_observer(|mut change: On<EntityTeleportChange>| change.event_mut().cancelled = true);
    let before = pig_positions(&mut server);
    let answers = in_one_tick(&mut server, operator, &[&format!("tp {PIG} 8 64 8")]);
    assert_eq!(
        (answers, pig_positions(&mut server)),
        (vec![("command.failed".to_owned(), true)], before)
    );
}

fn pig_positions(server: &mut PlayServer) -> Vec<DVec3> {
    let world = server.world();
    world
        .query_filtered::<&Transform, With<Mob>>()
        .iter(world)
        .map(|transform| transform.translation)
        .collect()
}

fn a_killed_player_is_not_selected(server: &mut PlayServer, operator: Entity) {
    let (victim, _) = server.join(VICTIM, "Victim");
    server.ticks(operator, 5);
    let player = server.player(victim);
    let before = *server.world().get::<Transform>(player).unwrap();
    let answers = in_one_tick(server, operator, &["kill Victim", "tp Victim ~ ~10 ~"]);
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

fn a_hit_reads_the_new_game_mode(server: &mut PlayServer, operator: Entity) {
    for (id, name, before, after, answer, health) in [
        (
            SECOND,
            "Second",
            "survival",
            "creative",
            ("commands.damage.invulnerable", true),
            20.0,
        ),
        (
            THIRD,
            "Third",
            "creative",
            "survival",
            ("commands.damage.success", false),
            15.0,
        ),
    ] {
        let (victim, _) = server.join(id, name);
        server.ticks(operator, 5);
        in_one_tick(server, operator, &[&format!("gamemode {before} {name}")]);
        let switch = format!("gamemode {after} {name}");
        let answers = in_one_tick(server, operator, &[&switch, &format!("damage {name} 5")]);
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

fn a_hit_settles_against_the_lower_maximum(server: &mut PlayServer, operator: Entity) {
    in_one_tick(
        server,
        operator,
        &["summon minecraft:pig 4 64 4 {NoAI:1b,UUID:[I;8,8,8,8]}"],
    );
    server.ticks(operator, 2);
    let lower = format!("attribute {LOWERED_PIG} minecraft:max_health base set 2");
    let hit = format!("damage {LOWERED_PIG} 2 minecraft:cactus");
    let answers = in_one_tick(server, operator, &[&lower, &hit]);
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
