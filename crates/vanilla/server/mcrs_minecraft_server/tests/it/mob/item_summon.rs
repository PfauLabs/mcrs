use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_server::{VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin};
use mcrs_minecraft_text::TextContent;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_wire::Bounded;

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, PlayServer};
use crate::mob::mob_replication::mobs_in;
use crate::support::{chats, stone_items};

const OPERATOR: Uuid = Uuid::from_u128(1);

pub(crate) fn start() -> PlayServer {
    let mut app = host_app::make_host_app();
    app.insert_resource(stone_items());
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(VanillaEntityPhysicsPlugin);
    app.add_plugins(VanillaItemEntityPlugin);
    PlayServer::start(app, &[(OPERATOR, 2)], 0)
}

pub(crate) fn reply_to_with<R: Send + 'static>(
    server: &mut PlayServer,
    operator: Entity,
    line: &str,
    job: impl FnOnce(&mut World) -> R + Send + 'static,
) -> (Text<Named>, R) {
    let (replies, answer) = server.send_to(
        operator,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
        job,
    );
    let reply = chats(&replies)
        .pop()
        .unwrap_or_else(|| panic!("{line} replies"));
    (reply, answer)
}

pub(crate) fn run(server: &mut PlayServer, operator: Entity, line: &str) -> String {
    run_to(server, operator, line, |_| ()).0
}

pub(crate) fn run_to<R: Send + 'static>(
    server: &mut PlayServer,
    operator: Entity,
    line: &str,
    job: impl FnOnce(&mut World) -> R + Send + 'static,
) -> (String, R) {
    let (reply, answer) = reply_to_with(server, operator, line, job);
    let TextContent::Translate { translate, .. } = &crate::support::unwrapped(&reply).content
    else {
        panic!("a translated reply: {reply:?}");
    };
    (translate.to_string(), answer)
}

fn item_values(world: &mut World) -> Vec<ItemEntity> {
    world.query::<&ItemEntity>().iter(world).copied().collect()
}

fn items(world: &mut World) -> Vec<(DVec3, u8)> {
    world
        .query_filtered::<(&Transform, &Count), With<Dropped>>()
        .iter(world)
        .map(|(placed, count)| (placed.translation, count.get()))
        .collect()
}

#[test]
fn summoned_items_need_a_stack_match_selectors_and_fall() {
    let mut server = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);

    a_summoned_item_without_its_stack_or_with_an_unknown_key_fails(&mut server, operator);
    an_entity_selector_finds_a_summoned_item_and_kill_removes_it(&mut server, operator);
    ien_spn_001_a_summoned_item_falls_onto_the_floor_with_its_stack(&mut server, operator);
    trk_sum_003_item_numbers_convert_to_shorts(&mut server, operator);
}

fn trk_sum_003_item_numbers_convert_to_shorts(server: &mut PlayServer, operator: Entity) {
    let value = |age, pickup_delay, health| ItemEntity {
        age,
        pickup_delay,
        health,
    };
    let rows = [
        (
            "Age:40000,PickupDelay:40000,Health:2.7d",
            value(-25534, -25536, 2),
        ),
        (
            "Age:2.7d,PickupDelay:40000.0d,Health:40000.0f",
            value(4, 32767, 32767),
        ),
        (r#"Age:-2.7d,PickupDelay:"7",Health:"7""#, value(-1, 0, 5)),
    ];
    for (nbt, expected) in rows {
        run(server, operator, "kill @e[type=minecraft:item]");
        let line = format!(
            r#"summon minecraft:item 4 70 4 {{Item:{{id:"minecraft:stone",count:1}},{nbt}}}"#
        );
        let (reply, values) = run_to(server, operator, &line, item_values);
        assert_eq!(reply, "commands.summon.success", "{nbt}");
        assert_eq!(values, [expected], "{nbt}");
    }
}

#[test]
fn a_taken_uuid_makes_no_entity() {
    let mut server = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);

    for line in [
        "summon minecraft:pig 4 64 4 {UUID:[I;0,0,0,1]}",
        r#"summon minecraft:item 4 70 4 {UUID:[I;0,0,0,1],Item:{id:"minecraft:stone",count:1}}"#,
    ] {
        assert_eq!(
            run(&mut server, operator, line),
            "commands.summon.failed.uuid",
            "the UUID of an online player: {line}"
        );
    }

    let item = |uuid: u8, count: u8| {
        format!(
            r#"summon minecraft:item 4 70 4 {{UUID:[I;0,0,0,{uuid}],Item:{{id:"minecraft:stone",count:{count}}}}}"#
        )
    };
    let pig = "summon minecraft:pig 4 64 4 {UUID:[I;0,0,0,3]}".to_owned();
    for line in [item(2, 2), item(2, 3), pig.clone(), pig, item(3, 4)] {
        server.queue(
            operator,
            &ServerboundChatCommand {
                command: Bounded(&line),
            },
        );
    }
    let (_, (mobs, counts)) = server.ticks_to(operator, 2, |world| {
        let mobs = mobs_in(world).len();
        let counts: Vec<u8> = world
            .query::<&Count>()
            .iter(world)
            .map(|count| count.get())
            .collect();
        (mobs, counts)
    });

    assert_eq!(mobs, 1, "the mob of the third UUID");
    assert_eq!(
        counts,
        [2],
        "the player holds its UUID, the first of two summons wins, and the mob is first"
    );
}

fn ien_spn_001_a_summoned_item_falls_onto_the_floor_with_its_stack(
    server: &mut PlayServer,
    operator: Entity,
) {
    let reply = run(
        server,
        operator,
        r#"summon minecraft:item 4 70 4 {Item:{id:"minecraft:stone",count:10},Age:5b,PickupDelay:10,Health:7.9d}"#,
    );
    let (_, (lying, values)) =
        server.ticks_to(operator, 60, |world| (items(world), item_values(world)));

    assert_eq!(reply, "commands.summon.success");
    assert_eq!(
        lying,
        [(DVec3::new(4.5, 64.0, 4.5), 10)],
        "R8: no start velocity; the stack falls and lies on the stone"
    );
    assert_eq!(
        values,
        [ItemEntity {
            age: 67,
            pickup_delay: 0,
            health: 7,
        }]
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
    let (_, left) = server.ticks_to(operator, 2, items);
    assert!(left.is_empty());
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

    let mut left = Vec::new();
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
        let (reply, lying) = run_to(server, operator, line, items);
        assert_eq!(reply, expected, "{line}");
        left = lying;
    }
    assert!(left.is_empty(), "kill removes the item entity");
}
