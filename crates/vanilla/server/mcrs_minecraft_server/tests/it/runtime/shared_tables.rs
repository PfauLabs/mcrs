use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_block_support::SupportAndConnections;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Versioned;
use mcrs_minecraft_engine_block::{BlockDropRules, BlockRules};
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_vanilla_block_drops::VanillaBlockDrops;

use crate::host_app;
use crate::support::placing_app_with;
use mcrs_minecraft_registry_fixtures::test_item_table;

#[derive(Debug, PartialEq, Eq)]
struct TableAddresses {
    rules: *const BlockRules<SupportAndConnections>,
    drops: *const BlockDropRules<VanillaBlockDrops>,
    loot: *const BakedLoot,
    physics: *const Tables,
}

impl TableAddresses {
    fn of(world: &World) -> Self {
        Self {
            rules: address(world),
            drops: address(world),
            loot: address(world),
            physics: address(world),
        }
    }
}

fn address<T: Send + Sync + 'static>(world: &World) -> *const T {
    Arc::as_ptr(world.resource::<Versioned<T>>().value())
}

fn open(app: &mut App, dimension: &str) -> Entity {
    host_app::materialise_sub_apps(app, &[(dimension, dimension)]);
    app.update();
    host_app::label_of(app, dimension)
}

#[test]
fn every_dimension_holds_the_tables_that_the_host_baked() {
    let mut app = placing_app_with(test_item_table());
    app.finish();
    host_app::drive_to_playing(&mut app);

    let first = open(&mut app, "minecraft:overworld");
    let second = open(&mut app, "minecraft:the_nether");
    app.update();

    let host = TableAddresses::of(app.world());
    for dimension in [first, second] {
        assert_eq!(
            TableAddresses::of(host_app::world(&mut app, dimension)),
            host
        );
    }
}
