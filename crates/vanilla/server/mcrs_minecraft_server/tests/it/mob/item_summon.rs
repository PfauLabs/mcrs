use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_mob::MobExtras;
use mcrs_minecraft_engine_mob::MobSpawnRequest;
use mcrs_minecraft_engine_mob::SpawnSetup;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_server::{VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin};
use mcrs_minecraft_text::TextContent;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_item_launch::ItemSpawnRequest;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::mob::mob_replication::mob_entities;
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
        .query_filtered::<(&Transform, &Count), With<Dropped>>()
        .iter(world)
        .map(|(placed, count)| (placed.translation, count.get()))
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
        assert_eq!(
            run(server, operator, &line),
            "commands.summon.success",
            "{nbt}"
        );
        let world = server.world();
        let values: Vec<ItemEntity> = world.query::<&ItemEntity>().iter(world).copied().collect();
        assert_eq!(values, [expected], "{nbt}");
    }
}

#[test]
fn a_taken_uuid_makes_no_entity() {
    let mut server = start();
    load_stone_column(&mut server);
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

    let request = |uuid: u128, count: u8| ItemSpawnRequest {
        stack: ItemStack::new(
            Kind(Item::Stone.id().number()),
            Count::new(count).expect("a count above 0"),
        ),
        position: DVec3::new(4.5, 70.0, 4.5),
        key: EntityUuid::from_u128(uuid),
        values: ItemEntity::default(),
        owner: None,
        thrower: None,
    };
    let world = server.world();
    world.write_message(request(OPERATOR.as_u128(), 1));
    world.write_message(request(2, 2));
    world.write_message(request(2, 3));
    world.write_message(MobSpawnRequest {
        entity_type: EntityType::Pig,
        position: DVec3::new(4.5, 64.0, 4.5),
        uuid: 3,
        setup: SpawnSetup::None,
        extras: MobExtras::default(),
    });
    world.write_message(request(3, 4));
    server.ticks(operator, 2);

    assert_eq!(
        mob_entities(&mut server).len(),
        1,
        "the mob of the third UUID"
    );
    let world = server.world();
    let counts: Vec<u8> = world
        .query::<&Count>()
        .iter(world)
        .map(|count| count.get())
        .collect();
    assert_eq!(
        counts,
        [2],
        "the player holds its UUID, the first of two requests wins, and the mob is first"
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
    server.ticks(operator, 60);

    assert_eq!(reply, "commands.summon.success");
    assert_eq!(
        items(server),
        [(DVec3::new(4.5, 64.0, 4.5), 10)],
        "R8: no start velocity; the stack falls and lies on the stone"
    );
    let world = server.world();
    let values: Vec<ItemEntity> = world.query::<&ItemEntity>().iter(world).copied().collect();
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
