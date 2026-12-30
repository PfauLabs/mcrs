use core::num::NonZeroU8;

use crate::support::test_item_table;
use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_enchantment::EnchantmentLevel;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::Died;
use mcrs_minecraft_engine_host::GamePauseHostPlugin;
use mcrs_minecraft_engine_item::{HolderCommandsExt, ItemCommandsExt, StackCommandsExt};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_slots::{InSlot, Slots};
use mcrs_minecraft_engine_tick::PauseWish;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
use mcrs_minecraft_item_stack_fixtures::enchanted;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_server::{
    VanillaBlocksPlugin, VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin,
    VanillaFallingBlockPlugin, VanillaItemEntityPlugin, VanillaMobLootPlugin,
};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_mob_loot::MobDeathDrops;
use mcrs_minecraft_vanilla_mob_loot::{DeathLootTable, DeathTable};
use mcrs_minecraft_vanilla_server_state::ServerStateCommandsPlugin;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::{StackValue, dropped, replies, set_host};
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;

const OPERATOR: Uuid = Uuid::from_u128(1);

struct CountRange {
    item: Item,
    least: u32,
    most: u32,
}

const REPEATS: u16 = 100;

struct Case {
    kind: &'static str,
    table: Option<&'static str>,
    how: How,
    drops: &'static [CountRange],
}

#[derive(Clone, Copy, Debug)]
enum How {
    Command,
    Looting,
    Seeded,
}

const CASES: [Case; 8] = [
    Case {
        kind: "minecraft:warden",
        table: Some("minecraft:entities/pig"),
        how: How::Command,
        drops: &[CountRange {
            item: Item::Porkchop,
            least: 1,
            most: 3,
        }],
    },
    Case {
        kind: "minecraft:pig",
        table: None,
        how: How::Command,
        drops: &[CountRange {
            item: Item::Porkchop,
            least: 1,
            most: 3,
        }],
    },
    Case {
        kind: "minecraft:cow",
        table: None,
        how: How::Command,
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
        how: How::Command,
        drops: &[CountRange {
            item: Item::Mutton,
            least: 1,
            most: 2,
        }],
    },
    Case {
        kind: "minecraft:chicken",
        table: None,
        how: How::Command,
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
        how: How::Command,
        drops: &[CountRange {
            item: Item::SculkCatalyst,
            least: 1,
            most: 1,
        }],
    },
    Case {
        kind: "minecraft:pig",
        table: None,
        how: How::Looting,
        drops: &[CountRange {
            item: Item::Porkchop,
            least: 301,
            most: 600,
        }],
    },
    Case {
        kind: "minecraft:cow",
        table: None,
        how: How::Seeded,
        drops: &[
            CountRange {
                item: Item::Leather,
                least: 0,
                most: 202,
            },
            CountRange {
                item: Item::Beef,
                least: 101,
                most: 303,
            },
        ],
    },
];

#[derive(Clone, Copy)]
pub(crate) enum Observing {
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
    drops.stacks.retain(|_| false);
}

fn add_stone(mut drops: On<MobDeathDrops>, mut commands: Commands) {
    let stone = commands.spawn_item(Kind(Item::Stone.id().number())).id();
    drops.stacks.push(stone);
}

fn replace(mut drops: On<MobDeathDrops>, mut commands: Commands) {
    let stone = commands.spawn_item(Kind(Item::Stone.id().number())).id();
    drops.stacks.retain(|_| false);
    drops.stacks.push(stone);
}

fn hold(drops: On<MobDeathDrops>, mut commands: Commands) {
    let chest = commands.spawn(Slots::new(27)).id();
    for &stack in &drops.stacks {
        commands.entity(stack).put_in(chest);
    }
}

pub(crate) fn start(observing: Observing) -> (PlayServer, Entity) {
    let mut app = host_app::make_host_app();
    app.insert_resource(test_item_table());
    app.add_plugins((
        GamePauseHostPlugin,
        CommandPlugin::<VanillaCommands>::new(),
        VanillaCommandsPlugin,
        ServerStateCommandsPlugin,
        VanillaBlocksPlugin,
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaItemEntityPlugin,
        VanillaFallingBlockPlugin,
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
        world.entity_mut(mob).insert(DeathLootTable {
            table: DeathTable::Table(table),
            seed: None,
        });
    }
    replies(
        server,
        operator,
        "kill 00000009-0000-0009-0000-000900000009",
    );
    server.ticks(operator, 2);
}

fn summoned(server: &mut PlayServer, operator: Entity, summon: &str) -> Entity {
    replies(server, operator, summon);
    server.ticks(operator, 2);
    let world = server.world_in(server.dim);
    world
        .query_filtered::<Entity, With<Mob>>()
        .single(world)
        .unwrap()
}

fn player_key(server: &mut PlayServer) -> EntityUuid {
    let world = server.world_in(server.dim);
    *world
        .query_filtered::<&EntityUuid, With<Player>>()
        .single(world)
        .unwrap()
}

fn die(
    server: &mut PlayServer,
    operator: Entity,
    mob: Entity,
    causing: Option<EntityUuid>,
    deaths: u16,
) {
    let generic = server
        .world_in(server.dim)
        .resource::<CurrentRegistries>()
        .entries::<DamageType>()
        .unwrap()
        .by_name(rl!("minecraft:generic"))
        .unwrap();
    let mut source = DamageSource::of(generic);
    source.cause.causing = causing;
    for death in 0..deaths {
        let position = DVec3::new(
            f64::from(death % 16),
            f64::from(64 + death / 256),
            f64::from(death / 16 % 16),
        );
        server.app.insert_resource(GameTime(i64::from(death)));
        server
            .world_in(server.dim)
            .resource_mut::<Messages<Died>>()
            .write(Died {
                target: mob,
                position,
                source,
            });
        server.ticks(operator, 1);
    }
    server.ticks(operator, 2);
}

fn give_looting_sword(server: &mut PlayServer) {
    let world = server.world_in(server.dim);
    let looting = world
        .resource::<CurrentRegistries>()
        .entries::<Enchantment>()
        .and_then(|entries| entries.by_name(rl!("minecraft:looting")))
        .unwrap();
    let sword = ItemStack::new(
        Kind(Item::IronSword.id().number()),
        Count::new(1).expect("a count above 0"),
    );
    let level = EnchantmentLevel {
        enchantment: looting,
        level: NonZeroU8::new(3).unwrap(),
    };
    let sword = enchanted(sword, &[level], &NoNames, &test_item_table()).unwrap();
    let player = world
        .query_filtered::<Entity, With<Player>>()
        .single(world)
        .unwrap();
    world.commands().entity(player).give(sword);
    world.flush();
}

fn total(dropped: &[StackValue], item: Item) -> u32 {
    dropped
        .iter()
        .filter(|stack| stack.item == item)
        .map(|stack| u32::from(stack.count))
        .sum()
}

#[test]
fn a_mob_that_dies_drops_the_items_of_its_loot_table() {
    for case in &CASES {
        let (mut server, operator) = start(Observing::Nothing);
        match case.how {
            How::Command => kill(&mut server, operator, case.kind, case.table),
            How::Looting => {
                give_looting_sword(&mut server);
                let summon = format!("summon {} 8 64 8", case.kind);
                let mob = summoned(&mut server, operator, &summon);
                let player = player_key(&mut server);
                die(&mut server, operator, mob, Some(player), REPEATS);
            }
            How::Seeded => {
                let summon = format!("summon {} 8 64 8 {{DeathLootTableSeed:7L}}", case.kind);
                let mob = summoned(&mut server, operator, &summon);
                die(&mut server, operator, mob, None, 1);
                let first = dropped(server.world_in(server.dim));
                die(&mut server, operator, mob, None, REPEATS);
                let all = dropped(server.world_in(server.dim));
                for &CountRange { item, .. } in case.drops {
                    assert_eq!(
                        total(&all, item),
                        total(&first, item) * u32::from(REPEATS + 1),
                        "{item:?}"
                    );
                }
            }
        }
        let dropped = dropped(server.world_in(server.dim));
        let mut matched = 0;
        for &CountRange { item, least, most } in case.drops {
            matched += dropped.iter().filter(|stack| stack.item == item).count();
            assert!(
                (least..=most).contains(&total(&dropped, item)),
                "{} {:?}: {item:?} in {dropped:?}",
                case.kind,
                case.how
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
    let player = player_key(&mut server);
    for (causing, gold) in [(None, false), (Some(player), true)] {
        die(&mut server, operator, mob, causing, 400);
        let found = dropped(server.world_in(dim))
            .iter()
            .any(|stack| stack.item == Item::GoldIngot);
        assert_eq!(found, gold, "{causing:?}");
    }
}
