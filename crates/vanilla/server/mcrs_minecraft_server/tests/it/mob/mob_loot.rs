use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::Died;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_host::GamePauseHostPlugin;
use mcrs_minecraft_engine_item::{ItemCommandsExt, StackCommandsExt};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_slots::{InSlot, Slots};
use mcrs_minecraft_engine_tick::PauseWish;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_server::{
    VanillaBlocksPlugin, VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin,
    VanillaItemEntityPlugin, VanillaMobLootPlugin,
};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_mob_loot::{DeathLootTable, MobDeathDrops};
use mcrs_minecraft_vanilla_server_state::ServerStateCommandsPlugin;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::{StackValue, dropped, replies, set_host};
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;

const OPERATOR: Uuid = Uuid::from_u128(1);

struct CountRange {
    item: Item,
    least: u8,
    most: u8,
}

struct Case {
    kind: &'static str,
    table: Option<&'static str>,
    drops: &'static [CountRange],
}

const CASES: [Case; 6] = [
    Case {
        kind: "minecraft:warden",
        table: Some("minecraft:entities/pig"),
        drops: &[CountRange {
            item: Item::Porkchop,
            least: 1,
            most: 3,
        }],
    },
    Case {
        kind: "minecraft:pig",
        table: None,
        drops: &[CountRange {
            item: Item::Porkchop,
            least: 1,
            most: 3,
        }],
    },
    Case {
        kind: "minecraft:cow",
        table: None,
        drops: &[
            CountRange {
                item: Item::Leather,
                least: 0,
                most: 2,
            },
            CountRange {
                item: Item::Beef,
                least: 1,
                most: 3,
            },
        ],
    },
    Case {
        kind: "minecraft:sheep",
        table: None,
        drops: &[CountRange {
            item: Item::Mutton,
            least: 1,
            most: 2,
        }],
    },
    Case {
        kind: "minecraft:chicken",
        table: None,
        drops: &[
            CountRange {
                item: Item::Feather,
                least: 0,
                most: 2,
            },
            CountRange {
                item: Item::Chicken,
                least: 1,
                most: 1,
            },
        ],
    },
    Case {
        kind: "minecraft:warden",
        table: None,
        drops: &[CountRange {
            item: Item::SculkCatalyst,
            least: 1,
            most: 1,
        }],
    },
];

#[derive(Clone, Copy)]
enum Observing {
    Nothing,
    Cancel,
    AddStone,
    Replace,
    Hold,
}

impl Plugin for Observing {
    fn build(&self, app: &mut App) {
        match self {
            Self::Nothing => {}
            Self::Cancel => {
                app.add_observer(cancel);
            }
            Self::AddStone => {
                app.add_observer(add_stone);
            }
            Self::Replace => {
                app.add_observer(replace);
            }
            Self::Hold => {
                app.add_observer(hold);
            }
        }
    }
}

fn cancel(mut drops: On<MobDeathDrops>) {
    drops.stacks.clear();
}

fn add_stone(mut drops: On<MobDeathDrops>, mut commands: Commands) {
    let stone = commands.spawn_item(Kind(Item::Stone.id().number())).id();
    drops.stacks.push(stone);
}

fn replace(mut drops: On<MobDeathDrops>, mut commands: Commands) {
    let stone = commands.spawn_item(Kind(Item::Stone.id().number())).id();
    drops.stacks.clear();
    drops.stacks.push(stone);
}

fn hold(drops: On<MobDeathDrops>, mut commands: Commands) {
    let chest = commands.spawn(Slots::new(27)).id();
    for &stack in &drops.stacks {
        commands.entity(stack).put_in(chest);
    }
}

fn start(observing: Observing) -> (PlayServer, Entity) {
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
    app.add_dimension_plugin(observing);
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
        let table = world
            .resource::<CurrentRegistries>()
            .entries()
            .unwrap()
            .by_name(ResourceLocation::parse(table).unwrap())
            .unwrap();
        world.entity_mut(mob).insert(DeathLootTable(table));
    }
    replies(
        server,
        operator,
        "kill 00000009-0000-0009-0000-000900000009",
    );
    server.ticks(operator, 2);
}

#[test]
fn a_mob_that_dies_drops_the_items_of_its_loot_table() {
    for case in &CASES {
        let (mut server, operator) = start(Observing::Nothing);
        kill(&mut server, operator, case.kind, case.table);
        let dropped = dropped(server.world_in(server.dim));
        let mut matched = 0;
        for &CountRange { item, least, most } in case.drops {
            let counts = dropped.iter().filter(|stack| stack.item == item);
            matched += counts.clone().count();
            let total: u8 = counts.map(|stack| stack.count).sum();
            assert!(
                (least..=most).contains(&total),
                "{}: {item:?} in {dropped:?}",
                case.kind
            );
        }
        assert_eq!(matched, dropped.len(), "{}: {dropped:?}", case.kind);
    }
}

struct Decision {
    observing: Observing,
    setup: &'static str,
    table: Option<&'static str>,
    drops: &'static [StackValue],
    held: &'static [Item],
}

#[test]
fn an_observer_and_a_game_rule_decide_what_a_death_drops() {
    let cases = [
        Decision {
            observing: Observing::Cancel,
            setup: "gamerule mob_drops true",
            table: None,
            drops: &[],
            held: &[],
        },
        Decision {
            observing: Observing::Nothing,
            setup: "gamerule mob_drops false",
            table: None,
            drops: &[],
            held: &[],
        },
        Decision {
            observing: Observing::AddStone,
            setup: "gamerule mob_drops true",
            table: Some("minecraft:entities/bat"),
            drops: &[StackValue {
                item: Item::Stone,
                count: 1,
            }],
            held: &[],
        },
        Decision {
            observing: Observing::Replace,
            setup: "gamerule mob_drops true",
            table: Some("minecraft:entities/pig"),
            drops: &[StackValue {
                item: Item::Stone,
                count: 1,
            }],
            held: &[],
        },
        Decision {
            observing: Observing::Hold,
            setup: "gamerule mob_drops true",
            table: Some("minecraft:entities/pig"),
            drops: &[],
            held: &[Item::Porkchop],
        },
    ];
    for Decision {
        observing,
        setup,
        table,
        drops,
        held,
    } in cases
    {
        let (mut server, operator) = start(observing);
        replies(&mut server, operator, setup);
        kill(&mut server, operator, "minecraft:chicken", table);
        let world = server.world_in(server.dim);
        assert_eq!(dropped(world), drops, "{setup}");
        let in_slots: Vec<Kind> = world
            .query_filtered::<&Kind, With<InSlot>>()
            .iter(world)
            .copied()
            .collect();
        let expected: Vec<Kind> = held.iter().map(|item| Kind(item.id().number())).collect();
        assert_eq!(in_slots, expected, "{setup}");
        let stacks = world.query::<&Kind>().iter(world).count();
        assert_eq!(stacks, drops.len() + held.len(), "stack entities: {setup}");
    }
}

#[test]
fn a_death_by_a_command_in_a_pause_still_drops() {
    let (mut server, operator) = start(Observing::Nothing);
    set_host(&mut server, PauseWish::Pause);
    server.ticks(operator, 2);
    kill(&mut server, operator, "minecraft:chicken", None);
    server.ticks(operator, 3);
    set_host(&mut server, PauseWish::Run);
    server.ticks(operator, 3);
    assert_ne!(dropped(server.world_in(server.dim)), []);
}

#[test]
fn only_a_death_by_a_player_drops_what_needs_a_player() {
    let (mut server, operator) = start(Observing::Nothing);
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
    let generic = world
        .resource::<CurrentRegistries>()
        .entries::<DamageType>()
        .unwrap()
        .by_name(rl!("minecraft:generic"))
        .unwrap();
    for (causing, gold) in [(None, false), (Some(player), true)] {
        let mut source = DamageSource::of(generic);
        source.cause.causing = causing;
        let found = (0..400).any(|death| {
            let position = DVec3::new(
                f64::from(death % 16),
                f64::from(64 + death / 256),
                f64::from(death / 16 % 16),
            );
            server.app.insert_resource(GameTime(i64::from(death)));
            server
                .world_in(dim)
                .resource_mut::<Messages<Died>>()
                .write(Died {
                    target: mob,
                    position,
                    source,
                });
            server.ticks(operator, 1);
            dropped(server.world_in(dim))
                .iter()
                .any(|stack| stack.item == Item::GoldIngot)
        });
        assert_eq!(found, gold, "{causing:?}");
    }
}
