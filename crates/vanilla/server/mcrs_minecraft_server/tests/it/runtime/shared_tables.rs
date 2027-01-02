use bevy_app::App;
use bevy_ecs::world::World;
use mcrs_minecraft_block_support::SupportAndConnections;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_job_fixtures::{DimensionJobs, JobPoint};
use mcrs_minecraft_engine_block::{BlockDropRules, BlockRules};
use mcrs_minecraft_engine_cells::DimSubAppHandle;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_server::VanillaFallingBlockPlugin;
use mcrs_minecraft_vanilla_block_drops::VanillaBlockDrops;

use crate::host_app;
use crate::support::placing_app_with;
use crate::support::test_item_table;

#[derive(Clone, Debug, PartialEq, Eq)]
struct TableAddresses {
    rules: usize,
    drops: usize,
    loot: usize,
    physics: usize,
}

impl TableAddresses {
    fn of(world: &World) -> Self {
        Self {
            rules: address::<BlockRules<SupportAndConnections>>(world),
            drops: address::<BlockDropRules<VanillaBlockDrops>>(world),
            loot: address::<BakedLoot>(world),
            physics: address::<Tables>(world),
        }
    }
}

fn address<T: Send + Sync + 'static>(world: &World) -> usize {
    std::ptr::from_ref(&**world.resource::<Baked<T>>()).addr()
}

fn open(app: &mut App, dimension: &str) -> TableAddresses {
    DimensionJobs::add_to(app, dimension.parse().expect("a valid dimension id"));
    host_app::materialise_sub_apps(app, &[(dimension, dimension)]);
    let label = host_app::label_of(app, dimension);
    let held = host_app::send_job(app, label, JobPoint::TickEnd, |world| {
        TableAddresses::of(world)
    });
    app.update();
    held.take().expect("the dimension ran its first tick")
}

#[test]
fn every_dimension_holds_the_tables_that_the_host_baked() {
    let mut app = placing_app_with(test_item_table());
    host_app::drive_to_playing(&mut app);

    let first = open(&mut app, "minecraft:overworld");
    let second = open(&mut app, "minecraft:the_nether");
    app.update();

    let host = TableAddresses::of(app.world());
    for held in [first, second] {
        assert_eq!(held, host);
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
    let built = host_app::look_when_built(&mut app, |world| {
        (TableAddresses::of(world), holds_falling_block_rules(world))
    });

    host_app::materialise_sub_apps(&mut app, &[("minecraft:overworld", "minecraft:overworld")]);

    let host = TableAddresses::of(app.world());
    let (held, holds_falling_blocks) = built.try_recv().expect("the dimension is built");
    assert_eq!(held, host);
    assert!(holds_falling_blocks);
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
