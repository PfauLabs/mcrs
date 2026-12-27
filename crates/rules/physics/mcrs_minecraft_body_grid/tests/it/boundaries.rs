use glam::DVec3;
use mcrs_minecraft_collision_query::NoEntities;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::intersects;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_world::BlockOverlay;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_physics_fixtures::TestFixture;
use mcrs_minecraft_physics_fixtures::TestWorld;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use rustc_hash::FxHashMap;

fn key(tick: u64) -> EntityUuid {
    EntityUuid::from_u128(u128::from(tick))
}

#[test]
fn an_overlay_reads_removed_blocks_as_air_even_where_the_base_has_masks() {
    let blocks = TestBlocks::new();
    let tables = Tables::new(blocks.table.clone());
    let mut world = TestWorld::new();
    world.fill(BlockPos::new(0, 0, 0), BlockPos::new(2, 0, 2), blocks.stone);
    world.build_masks(&blocks.table);
    let mut removed = FxHashMap::default();
    removed.insert(BlockPos::new(1, 0, 1), BlockStateId::AIR);
    let overlay = BlockOverlay {
        base: &world,
        blocks: &removed,
    };
    let entity = QueryEntity {
        key: key(0),
        ..TestFixture::query_entity(DVec3::ZERO)
    };
    let inside = |x: f64| Aabb::new(DVec3::new(x, 0.2, 1.2), DVec3::new(x + 0.6, 0.8, 1.8));
    let mut found = Vec::new();
    let base = View::new(&world, &NoEntities, &tables);
    let over = View::new(&overlay, &NoEntities, &tables);
    assert!(
        intersects(base, &entity, inside(1.2), &mut found),
        "the base still holds the block"
    );
    assert!(
        !intersects(over, &entity, inside(1.2), &mut found),
        "the overlay removed it"
    );
    assert!(
        intersects(over, &entity, inside(0.2), &mut found),
        "the overlay keeps the other blocks"
    );
}
