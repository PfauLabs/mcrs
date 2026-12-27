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
use mcrs_minecraft_entity_key::{BirthSource, EntityUuid};
use mcrs_minecraft_item_entity::{Cause, ItemEntity};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_server::{
    VanillaBlocksPlugin, VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin,
    VanillaItemEntityPlugin, VanillaMobLootPlugin,
};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_item_launch::{Form, ItemEntityCommandsExt, Launch};
use mcrs_minecraft_vanilla_mob_loot::{DeathLootTable, MobDeathDrops};
use mcrs_minecraft_vanilla_server_state::ServerStateCommandsPlugin;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::{dropped, replies, set_host};
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;

const DAMAGE: Id<DamageType> = Id::checked(0, 1).expect("an id");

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

#[derive(Clone, Copy)]
enum Observing {
    Nothing,
    Cancel,
    AddStone,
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
            Self::Hold => {
                app.add_observer(hold);
            }
        }
    }
}

fn cancel(drops: On<MobDeathDrops>, mut commands: Commands) {
    for &stack in &drops.stacks {
        commands.entity(stack).despawn();
    }
}

fn add_stone(drops: On<MobDeathDrops>, mut commands: Commands) {
    commands
        .spawn_item(Kind(Item::Stone.id().number()))
        .launch(Launch {
            source: BirthSource::Entity(drops.uuid),
            form: Form::Default(drops.position),
            values: ItemEntity::with_pickup_delay(Cause::MobDrop.pickup_delay()),
        });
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

#[test]
fn a_mob_that_dies_drops_the_items_of_its_loot_table() {
    for case in &CASES {
        let (mut server, operator) = start(Observing::Nothing);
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
fn an_observer_and_a_game_rule_decide_what_a_death_drops() {
    let cases: [(Observing, &str, Option<&str>, &[(Item, u8)], &[Item]); 4] = [
        (Observing::Cancel, "gamerule mob_drops true", None, &[], &[]),
        (
            Observing::Nothing,
            "gamerule mob_drops false",
            None,
            &[],
            &[],
        ),
        (
            Observing::AddStone,
            "gamerule mob_drops true",
            Some("minecraft:entities/bat"),
            &[(Item::Stone, 1)],
            &[],
        ),
        (
            Observing::Hold,
            "gamerule mob_drops true",
            Some("minecraft:entities/pig"),
            &[],
            &[Item::Porkchop],
        ),
    ];
    for (observing, setup, table, drops, held) in cases {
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
    for (causing, gold) in [(None, false), (Some(player), true)] {
        let mut source = DamageSource::of(DAMAGE);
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
                .any(|&(item, _)| item == Item::GoldIngot)
        });
        assert_eq!(found, gold, "{causing:?}");
    }
}
