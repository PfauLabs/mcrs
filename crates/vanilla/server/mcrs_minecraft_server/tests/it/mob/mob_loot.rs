use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::world::World;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_server::{
    VanillaBlocksPlugin, VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin,
    VanillaItemEntityPlugin, VanillaMobLootPlugin,
};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_mob_loot::MobLootDrop;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::replies;

const OPERATOR: Uuid = Uuid::from_u128(1);

type Range = (Item, u8, u8);

struct Case {
    kind: &'static str,
    drops: &'static [Range],
}

const CASES: [Case; 5] = [
    Case {
        kind: "minecraft:pig",
        drops: &[(Item::Porkchop, 1, 3)],
    },
    Case {
        kind: "minecraft:cow",
        drops: &[(Item::Leather, 0, 2), (Item::Beef, 1, 3)],
    },
    Case {
        kind: "minecraft:sheep",
        drops: &[(Item::Mutton, 1, 2)],
    },
    Case {
        kind: "minecraft:chicken",
        drops: &[(Item::Feather, 0, 2), (Item::Chicken, 1, 1)],
    },
    Case {
        kind: "minecraft:warden",
        drops: &[(Item::SculkCatalyst, 1, 1)],
    },
];

#[derive(Clone)]
struct CancelDrops;

impl Plugin for CancelDrops {
    fn build(&self, app: &mut App) {
        app.add_observer(cancel);
    }
}

fn cancel(mut drop: On<MobLootDrop>) {
    drop.cancelled = true;
}

fn start(cancelled: bool) -> (PlayServer, Entity) {
    let mut app = host_app::make_host_app();
    app.insert_resource(test_item_table());
    app.add_plugins((
        CommandPlugin::<VanillaCommands>::new(),
        VanillaCommandsPlugin,
        VanillaBlocksPlugin::default(),
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaItemEntityPlugin,
        VanillaMobLootPlugin,
    ));
    if cancelled {
        app.add_dimension_plugin(CancelDrops);
    }
    let mut server = PlayServer::start(app, &[(OPERATOR, 4)], 0);
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    (server, operator)
}

fn kill_one(server: &mut PlayServer, operator: Entity, kind: &str) {
    replies(
        server,
        operator,
        &format!("summon {kind} 8 64 8 {{UUID:[I;9,9,9,9]}}"),
    );
    server.ticks(operator, 2);
    replies(
        server,
        operator,
        "kill 00000009-0000-0009-0000-000900000009",
    );
    server.ticks(operator, 2);
}

fn dropped(world: &mut World) -> Vec<(Item, u8)> {
    world
        .query_filtered::<(&Kind, &Count), With<Dropped>>()
        .iter(world)
        .map(|(kind, count)| (Item::from_protocol_id(kind.0).unwrap(), count.get()))
        .collect()
}

#[test]
fn a_mob_that_dies_drops_the_items_of_its_loot_table() {
    for case in &CASES {
        let (mut server, operator) = start(false);
        kill_one(&mut server, operator, case.kind);
        let dropped = dropped(server.world());
        for &(item, count) in &dropped {
            assert!(
                case.drops
                    .iter()
                    .any(|&(of, least, most)| of == item && (least..=most).contains(&count)),
                "{}: {dropped:?}",
                case.kind
            );
        }
        for &(item, least, _) in case.drops {
            assert!(
                least == 0 || dropped.iter().any(|&(of, _)| of == item),
                "{}: {item:?} in {dropped:?}",
                case.kind
            );
        }
    }
}

#[test]
fn a_cancelled_drop_spawns_nothing() {
    let (mut server, operator) = start(true);
    kill_one(&mut server, operator, "minecraft:chicken");
    assert_eq!(dropped(server.world()), []);
}
