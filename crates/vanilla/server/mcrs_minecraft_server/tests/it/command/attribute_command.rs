use bevy_ecs::entity::Entity;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_server::{VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin};
use mcrs_minecraft_text::{TextContent, TranslateArg};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::{chats, replies};

const OPERATOR: Uuid = Uuid::from_u128(1);
const PIG: &str = "00000009-0000-0009-0000-000900000009";

fn start() -> PlayServer {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(VanillaEntityPhysicsPlugin);
    app.add_plugins(VanillaEntityAttributesPlugin);
    PlayServer::start(app, &[(OPERATOR, 4)], 0)
}

fn answer(server: &mut PlayServer, operator: Entity, line: &str) -> (String, Option<f64>) {
    let replies = replies(server, operator, line);
    server.ticks(operator, 1);
    let reply = replies
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("{line} gets an answer"));
    let TextContent::Translate {
        translate, with, ..
    } = &crate::support::unwrapped(&reply).content
    else {
        panic!("{line}: a translated answer: {reply:?}");
    };
    let number = with.iter().find_map(|argument| match argument {
        TranslateArg::Number(NbtTag::Double(number)) => Some(*number),
        _ => None,
    });
    (translate.to_string(), number)
}

#[test]
fn attribute_sets_reads_and_resets_the_base_of_a_mob() {
    let mut server = start();
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    answer(
        &mut server,
        operator,
        "summon minecraft:pig 4 64 4 {UUID:[I;9,9,9,9]}",
    );
    server.ticks(operator, 2);
    let max_health = format!("attribute {PIG} minecraft:max_health");
    let cases = [
        ("get", "commands.attribute.value.get.success", Some(10.0)),
        (
            "base set 5000",
            "commands.attribute.base_value.set.success",
            Some(5000.0),
        ),
        ("get", "commands.attribute.value.get.success", Some(1024.0)),
        (
            "base get 0.5",
            "commands.attribute.base_value.get.success",
            Some(5000.0),
        ),
        (
            "base reset",
            "commands.attribute.base_value.reset.success",
            Some(10.0),
        ),
        (
            "get 2.5",
            "commands.attribute.value.get.success",
            Some(10.0),
        ),
    ];
    for (form, key, number) in cases {
        let line = format!("{max_health} {form}");
        assert_eq!(
            answer(&mut server, operator, &line),
            (key.to_owned(), number),
            "{line}"
        );
    }
    for (line, key) in [
        (
            format!("attribute {PIG} minecraft:attack_damage base set 1"),
            "commands.attribute.failed.no_attribute",
        ),
        (
            "attribute @e[type=minecraft:pig,limit=1] minecraft:nope get".to_owned(),
            "argument.resource.not_found",
        ),
    ] {
        assert_eq!(
            answer(&mut server, operator, &line),
            (key.to_owned(), None),
            "{line}"
        );
    }
}

#[test]
fn attribute_sets_and_resets_the_base_of_a_player() {
    let mut server = start();
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    let cases = [
        (
            "base set 40",
            "commands.attribute.base_value.set.success",
            40.0,
        ),
        ("get", "commands.attribute.value.get.success", 40.0),
        (
            "base reset",
            "commands.attribute.base_value.reset.success",
            20.0,
        ),
        ("get", "commands.attribute.value.get.success", 20.0),
    ];
    for (form, key, number) in cases {
        let line = format!("attribute @p minecraft:max_health {form}");
        assert_eq!(
            answer(&mut server, operator, &line),
            (key.to_owned(), Some(number)),
            "{line}"
        );
    }
}

#[test]
fn attribute_get_reads_a_base_that_a_command_of_the_same_tick_set() {
    let mut server = start();
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    for line in [
        "attribute @p minecraft:max_health base set 40",
        "attribute @p minecraft:max_health get",
    ] {
        server.queue(
            operator,
            &ServerboundChatCommand {
                command: Bounded(line),
            },
        );
    }
    let replies = chats(&server.ticks(operator, 1));
    let got = replies.iter().find_map(|reply| match &reply.content {
        TextContent::Translate {
            translate, with, ..
        } if translate.as_ref() == "commands.attribute.value.get.success" => {
            with.iter().find_map(|argument| match argument {
                TranslateArg::Number(NbtTag::Double(number)) => Some(*number),
                _ => None,
            })
        }
        _ => None,
    });
    assert_eq!(got, Some(40.0), "{replies:?}");
}

#[test]
fn a_lower_max_health_lowers_the_health_of_a_player() {
    let mut server = start();
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    let player = server.player(operator);
    answer(
        &mut server,
        operator,
        "attribute @p minecraft:max_health base set 10",
    );
    let health = host_app::health_view(server.world(), player)
        .expect("a living player")
        .health
        .health;
    assert_eq!(health, 10.0);
}
