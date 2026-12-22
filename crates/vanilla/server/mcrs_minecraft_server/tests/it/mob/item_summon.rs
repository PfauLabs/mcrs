use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_server::{VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin};
use mcrs_minecraft_text::TextContent;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::{chats, stone_items};

const OPERATOR: Uuid = Uuid::from_u128(1);

fn start() -> PlayServer {
    let mut app = host_app::make_host_app();
    app.insert_resource(stone_items());
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(VanillaEntityPhysicsPlugin);
    app.add_plugins(VanillaItemEntityPlugin);
    PlayServer::start(app, &[(OPERATOR, 2)], 0)
}

fn run(server: &mut PlayServer, operator: Entity, line: &str) -> String {
    let replies = server.send(
        operator,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
    );
    let reply = chats(&replies)
        .pop()
        .unwrap_or_else(|| panic!("{line} replies"));
    let TextContent::Translate { translate, .. } = &crate::support::unwrapped(&reply).content
    else {
        panic!("a translated reply: {reply:?}");
    };
    translate.to_string()
}

fn items(server: &mut PlayServer) -> Vec<(DVec3, u8)> {
    let world = server.world();
    world
        .query::<(&Dropped, &Count)>()
        .iter(world)
        .map(|(dropped, count)| (dropped.pos, count.get()))
        .collect()
}

#[test]
fn ien_spn_001_a_summoned_item_falls_onto_the_floor_with_its_stack() {
    let mut server = start();
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);

    let reply = run(
        &mut server,
        operator,
        r#"summon minecraft:item 4 70 4 {Item:{id:"minecraft:stone",count:10},PickupDelay:10s}"#,
    );
    server.ticks(operator, 60);

    assert_eq!(reply, "commands.summon.success");
    assert_eq!(
        items(&mut server),
        [(DVec3::new(4.5, 64.0, 4.5), 10)],
        "R8: no start velocity; the stack falls and lies on the stone"
    );
}

#[test]
fn a_summoned_item_without_its_stack_or_with_an_unknown_key_fails() {
    let mut server = start();
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);

    for line in [
        "summon minecraft:item 4 70 4",
        r"summon minecraft:item 4 70 4 {Age:5s}",
        r#"summon minecraft:item 4 70 4 {Item:{id:"minecraft:stone",count:1},Glowing:1b}"#,
    ] {
        assert_eq!(
            run(&mut server, operator, line),
            "commands.summon.failed",
            "{line}"
        );
    }
    server.ticks(operator, 2);
    assert!(items(&mut server).is_empty());
}

#[test]
fn an_entity_selector_finds_a_summoned_item_and_kill_removes_it() {
    let mut server = start();
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    let summoned = run(
        &mut server,
        operator,
        r#"summon minecraft:item 4 70 4 {Item:{id:"minecraft:stone",count:1}}"#,
    );
    assert_eq!(summoned, "commands.summon.success");
    server.ticks(operator, 2);

    for (line, expected) in [
        (
            "execute if entity @e[type=minecraft:item]",
            "commands.execute.conditional.pass_count",
        ),
        (
            "execute if entity @a[type=minecraft:item]",
            "commands.execute.conditional.fail",
        ),
        (
            "kill @e[type=minecraft:item]",
            "commands.kill.success.single",
        ),
        (
            "execute if entity @e[type=minecraft:item]",
            "commands.execute.conditional.fail",
        ),
    ] {
        assert_eq!(run(&mut server, operator, line), expected, "{line}");
    }
    assert!(
        items(&mut server).is_empty(),
        "kill removes the item entity"
    );
}
