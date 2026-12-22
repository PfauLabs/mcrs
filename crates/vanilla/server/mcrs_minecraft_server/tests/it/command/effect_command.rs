use bevy_ecs::entity::Entity;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_effect::MobEffectPlugin;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::{TextContent, TranslateArg};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;

use crate::host_app::{self, PlayServer};
use crate::support::{replies, unwrapped};

const OPERATOR: Uuid = Uuid::from_u128(1);

fn start() -> PlayServer {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_dimension_plugin(MobEffectPlugin);
    PlayServer::start(app, &[(OPERATOR, 4)], 0)
}

fn answer(server: &mut PlayServer, operator: Entity, line: &str) -> (String, Vec<i32>) {
    let replies = replies(server, operator, line);
    server.ticks(operator, 2);
    let reply = replies
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("{line} gets an answer"));
    let TextContent::Translate {
        translate, with, ..
    } = &unwrapped(&reply).content
    else {
        panic!("{line}: a translated answer: {reply:?}");
    };
    let numbers = with
        .iter()
        .filter_map(|argument| match argument {
            TranslateArg::Number(NbtTag::Int(number)) => Some(*number),
            _ => None,
        })
        .collect();
    (translate.to_string(), numbers)
}

#[test]
fn effect_give_and_clear_report_what_each_edit_changed() {
    let mut server = start();
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    let cases: [(&str, &str, &[i32]); 11] = [
        (
            "effect give @s minecraft:speed",
            "commands.effect.give.success.single",
            &[1],
        ),
        (
            "effect give @s minecraft:speed 1",
            "commands.effect.give.failed.single",
            &[1],
        ),
        (
            "effect give @s minecraft:jump_boost infinite",
            "commands.effect.give.success.single",
            &[1],
        ),
        (
            "effect give @s minecraft:jump_boost 1000000",
            "commands.effect.give.failed.single",
            &[1],
        ),
        (
            "effect give @s minecraft:jump_boost infinite 0 true",
            "commands.effect.give.success.single",
            &[1],
        ),
        (
            "effect clear @s minecraft:haste",
            "commands.effect.clear.specific.failed.single",
            &[],
        ),
        (
            "effect clear @s minecraft:speed",
            "commands.effect.clear.specific.success.single",
            &[1],
        ),
        (
            "effect clear @a",
            "commands.effect.clear.everything.success.single",
            &[],
        ),
        (
            "effect clear",
            "commands.effect.clear.everything.failed",
            &[],
        ),
        (
            "effect give @s #minecraft:nope",
            "argument.resource_tag.not_found",
            &[],
        ),
        (
            "effect give @s minecraft:speed 0",
            "argument.integer.low",
            &[],
        ),
    ];
    for (line, key, numbers) in cases {
        let (translate, found) = answer(&mut server, operator, line);
        assert_eq!(translate, key, "{line}");
        if !numbers.is_empty() {
            assert_eq!(found, numbers, "{line}");
        }
    }
}
