use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_server::{VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin};
use mcrs_minecraft_text::TextContent;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::mob::mob_replication::mob_entities;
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
    translated(&reply)
}

fn translated(reply: &Text<Named>) -> String {
    let TextContent::Translate { translate, .. } = &crate::support::unwrapped(reply).content else {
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
fn summoned_items_need_a_stack_match_selectors_and_fall() {
    let mut server = start();
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);

    a_summoned_item_without_its_stack_or_with_an_unknown_key_fails(&mut server, operator);
    an_entity_selector_finds_a_summoned_item_and_kill_removes_it(&mut server, operator);
    a_summon_with_the_uuid_of_an_online_player_fails(&mut server, operator);
    the_second_of_two_summons_with_one_uuid_in_one_tick_fails(&mut server, operator);
    ien_spn_001_a_summoned_item_falls_onto_the_floor_with_its_stack(&mut server, operator);
}

fn a_summon_with_the_uuid_of_an_online_player_fails(server: &mut PlayServer, operator: Entity) {
    for line in [
        "summon minecraft:pig 4 64 4 {UUID:[I;0,0,0,1]}",
        r#"summon minecraft:item 4 70 4 {UUID:[I;0,0,0,1],Item:{id:"minecraft:stone",count:1}}"#,
    ] {
        assert_eq!(
            run(server, operator, line),
            "commands.summon.failed.uuid",
            "{line}"
        );
    }
}

fn the_second_of_two_summons_with_one_uuid_in_one_tick_fails(
    server: &mut PlayServer,
    operator: Entity,
) {
    let item =
        r#"summon minecraft:item 4 70 4 {UUID:[I;7,7,7,7],Item:{id:"minecraft:stone",count:1}}"#;
    let pig = "summon minecraft:pig 4 70 4 {UUID:[I;7,7,7,7]}";
    for (lines, counts) in [([item, pig], (1, 0)), ([pig, item], (0, 1))] {
        for line in lines {
            server.queue(
                operator,
                &ServerboundChatCommand {
                    command: Bounded(line),
                },
            );
        }
        let answers: Vec<String> = chats(&server.ticks(operator, 2))
            .iter()
            .map(translated)
            .collect();
        assert_eq!(
            answers,
            ["commands.summon.success", "commands.summon.failed.uuid"]
        );
        assert_eq!(
            (items(server).len(), mob_entities(server).len()),
            counts,
            "{lines:?}"
        );
        let kill = "kill 00000007-0000-0007-0000-000700000007";
        assert_eq!(run(server, operator, kill), "commands.kill.success.single");
        server.ticks(operator, 25);
    }
}

fn ien_spn_001_a_summoned_item_falls_onto_the_floor_with_its_stack(
    server: &mut PlayServer,
    operator: Entity,
) {
    let reply = run(
        server,
        operator,
        r#"summon minecraft:item 4 70 4 {Item:{id:"minecraft:stone",count:10},PickupDelay:10s}"#,
    );
    server.ticks(operator, 60);

    assert_eq!(reply, "commands.summon.success");
    assert_eq!(
        items(server),
        [(DVec3::new(4.5, 64.0, 4.5), 10)],
        "R8: no start velocity; the stack falls and lies on the stone"
    );
}

fn a_summoned_item_without_its_stack_or_with_an_unknown_key_fails(
    server: &mut PlayServer,
    operator: Entity,
) {
    for line in [
        "summon minecraft:item 4 70 4",
        r"summon minecraft:item 4 70 4 {Age:5s}",
        r#"summon minecraft:item 4 70 4 {Item:{id:"minecraft:stone",count:1},Glowing:1b}"#,
    ] {
        assert_eq!(
            run(server, operator, line),
            "commands.summon.failed",
            "{line}"
        );
    }
    server.ticks(operator, 2);
    assert!(items(server).is_empty());
}

fn an_entity_selector_finds_a_summoned_item_and_kill_removes_it(
    server: &mut PlayServer,
    operator: Entity,
) {
    let summoned = run(
        server,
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
        assert_eq!(run(server, operator, line), expected, "{line}");
    }
    assert!(items(server).is_empty(), "kill removes the item entity");
}
