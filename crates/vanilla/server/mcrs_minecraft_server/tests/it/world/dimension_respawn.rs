use mcrs_minecraft_dimension_key::{dimension_keys, dimension_type_keys};
use mcrs_minecraft_engine_dimension::{DimDespawnQueue, DimSpawnQueue, DimSpawnRequest};
use mcrs_minecraft_engine_server::runner;
use mcrs_minecraft_worldgen_seed_map::SeedMap;

use crate::host_app::label_of;
use crate::support::dimension_type;
use crate::world::world_server::{OVERWORLD, WorldServer, cell_worlds, wait_for_generation};

#[test]
fn a_dimension_spawned_again_decorates_as_before() {
    let mut app = WorldServer::default().start();
    let first = label_of(&app, OVERWORLD);
    wait_for_generation(&mut app, first);
    let indexed_first = cell_worlds(&mut app, first)
        .iter()
        .any(|world| world.contains_resource::<SeedMap>());

    app.world_mut()
        .resource_mut::<DimDespawnQueue>()
        .0
        .push(first);
    runner::drain_dim_despawn_queue(&mut app);
    app.world_mut()
        .resource_mut::<DimSpawnQueue>()
        .0
        .push(DimSpawnRequest {
            dimension: dimension_keys::OVERWORLD.into(),
            dimension_type: dimension_type(dimension_type_keys::OVERWORLD),
        });
    runner::drain_dim_spawn_queue(&mut app);

    let again = label_of(&app, OVERWORLD);
    assert_ne!(again, first, "the overworld was not spawned again");
    wait_for_generation(&mut app, again);
    let indexed_again = cell_worlds(&mut app, again)
        .iter()
        .any(|world| world.contains_resource::<SeedMap>());
    assert!(indexed_first, "the first overworld has a structure index");
    assert_eq!(
        indexed_again, indexed_first,
        "the overworld spawned again lost its structure index"
    );
}
