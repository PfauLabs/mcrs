use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_engine_damage::Died;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_host::GamePauseHostPlugin;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_tick::{PauseRequest, PauseWish};
use mcrs_minecraft_entity_key::EntityUuid;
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
use mcrs_minecraft_vanilla_mob_loot::{DeathLootTable, MobLootDrop};
use mcrs_minecraft_vanilla_server_state::ServerStateCommandsPlugin;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::replies;

const OPERATOR: Uuid = Uuid::from_u128(1);

type Stacked = (Item, u8, u8);

struct Case {
    kind: &'static str,
    table: Option<&'static str>,
    drops: &'static [Stacked],
}

const CASES: [Case; 6] = [
    Case {
        kind: "minecraft:warden",
        table: Some("minecraft:entities/pig"),
        drops: &[(Item::Porkchop, 1, 3)],
    },
    Case {
        kind: "minecraft:pig",
        table: None,
        drops: &[(Item::Porkchop, 1, 3)],
    },
    Case {
        kind: "minecraft:cow",
        table: None,
        drops: &[(Item::Leather, 0, 2), (Item::Beef, 1, 3)],
    },
    Case {
        kind: "minecraft:sheep",
        table: None,
        drops: &[(Item::Mutton, 1, 2)],
    },
    Case {
        kind: "minecraft:chicken",
        table: None,
        drops: &[(Item::Feather, 0, 2), (Item::Chicken, 1, 1)],
    },
    Case {
        kind: "minecraft:warden",
        table: None,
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
        GamePauseHostPlugin,
        CommandPlugin::<VanillaCommands>::new(),
        VanillaCommandsPlugin,
        ServerStateCommandsPlugin,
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

fn kill(server: &mut PlayServer, operator: Entity, kind: &str, table: Option<&str>) {
    replies(
        server,
        operator,
        &format!("summon {kind} 8 64 8 {{UUID:[I;9,9,9,9]}}"),
    );
    server.ticks(operator, 2);
    if let Some(table) = table {
        let world = server.world_in(server.dim);
        let mob = world
            .query_filtered::<Entity, With<Mob>>()
            .single(world)
            .unwrap();
        world
            .entity_mut(mob)
            .insert(DeathLootTable(table.parse().unwrap()));
    }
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
        kill(&mut server, operator, case.kind, case.table);
        let dropped = dropped(server.world_in(server.dim));
        let mut matched = 0;
        for &(item, least, most) in case.drops {
            let counts = dropped.iter().filter(|&&(of, _)| of == item);
            matched += counts.clone().count();
            let total: u8 = counts.map(|&(_, count)| count).sum();
            assert!(
                (least..=most).contains(&total),
                "{}: {item:?} in {dropped:?}",
                case.kind
            );
        }
        assert_eq!(matched, dropped.len(), "{}: {dropped:?}", case.kind);
    }
}

#[test]
fn a_cancelled_drop_and_a_false_game_rule_spawn_nothing() {
    for (cancelled, setup) in [
        (true, "gamerule mob_drops true"),
        (false, "gamerule mob_drops false"),
    ] {
        let (mut server, operator) = start(cancelled);
        replies(&mut server, operator, setup);
        kill(&mut server, operator, "minecraft:chicken", None);
        assert_eq!(dropped(server.world_in(server.dim)), [], "{setup}");
    }
}

#[test]
fn a_death_by_a_command_in_a_pause_still_drops() {
    let (mut server, operator) = start(false);
    set_host(&mut server, PauseWish::Pause);
    server.ticks(operator, 2);
    kill(&mut server, operator, "minecraft:chicken", None);
    server.ticks(operator, 3);
    set_host(&mut server, PauseWish::Run);
    server.ticks(operator, 3);
    assert_ne!(dropped(server.world_in(server.dim)), []);
}

fn set_host(server: &mut PlayServer, wish: PauseWish) {
    server
        .app
        .world_mut()
        .resource_mut::<PauseRequest>()
        .set_host(wish);
}

#[test]
fn only_a_death_by_a_player_drops_what_needs_a_player() {
    let (mut server, operator) = start(false);
    replies(
        &mut server,
        operator,
        "summon minecraft:zombified_piglin 8 64 8",
    );
    server.ticks(operator, 2);
    let dim = server.dim;
    let world = server.world_in(dim);
    let mob = world
        .query_filtered::<Entity, With<Mob>>()
        .single(world)
        .unwrap();
    let player = *world
        .query_filtered::<&EntityUuid, With<Player>>()
        .single(world)
        .unwrap();
    for (causing, gold) in [(None, false), (Some(player), true)] {
        let mut source = DamageSource::of(0);
        source.cause.causing = causing;
        for death in 0..400 {
            let position = DVec3::new(
                f64::from(death % 16),
                f64::from(64 + death / 256),
                f64::from(death / 16 % 16),
            );
            server
                .world_in(dim)
                .resource_mut::<Messages<Died>>()
                .write(Died {
                    target: mob,
                    position,
                    source,
                });
        }
        server.ticks(operator, 2);
        let found = dropped(server.world_in(dim))
            .iter()
            .any(|&(item, _)| item == Item::GoldIngot);
        assert_eq!(found, gold, "{causing:?}");
    }
}
