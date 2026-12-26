use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_block_support::SupportAndConnections;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block::{BlockDropRules, BlockRules};
use mcrs_minecraft_engine_cells::DimSubAppHandle;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_server::VanillaFallingBlockPlugin;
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
    std::ptr::from_ref(&**world.resource::<Baked<T>>())
}

fn open(app: &mut App, dimension: &str) -> Entity {
    host_app::materialise_sub_apps(app, &[(dimension, dimension)]);
    app.update();
    host_app::label_of(app, dimension)
}

#[test]
fn every_dimension_holds_the_tables_that_the_host_baked() {
    let mut app = placing_app_with(test_item_table());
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

fn holds_falling_block_rules(world: &World) -> bool {
    world.components().iter_registered().any(|(id, info)| {
        info.name().to_string().ends_with("FallingBlockRules>")
            && world.get_resource_by_id(id).is_some()
    })
}

#[test]
fn a_dimension_opened_before_the_first_update_holds_the_baked_tables() {
    let mut app = placing_app_with(test_item_table());
    app.add_plugins(VanillaFallingBlockPlugin);

    host_app::materialise_sub_apps(&mut app, &[("minecraft:overworld", "minecraft:overworld")]);
    let dimension = host_app::label_of(&app, "minecraft:overworld");

    let host = TableAddresses::of(app.world());
    let world = host_app::world(&mut app, dimension);
    assert_eq!(TableAddresses::of(world), host);
    assert!(holds_falling_block_rules(world));
}

#[test]
fn a_dimension_opened_before_finish_is_refused() {
    let mut app = placing_app_with(test_item_table());

    host_app::enqueue_spawn(&mut app, "minecraft:overworld", "minecraft:overworld");
    host_app::carry_out_orders_until(&mut app, host_app::orders_are_answered);
    assert_eq!(
        app.should_exit(),
        None,
        "a refused dimension is no refused start"
    );

    let mut opened = app.world_mut().query::<&DimSubAppHandle>();
    assert_eq!(opened.iter(app.world()).count(), 0);
}
