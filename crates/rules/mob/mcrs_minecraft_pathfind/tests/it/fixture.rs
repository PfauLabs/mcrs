use crate::special::{self, Special};
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_pathfind::PathTypeTable;
use mcrs_minecraft_physics_fixtures::{TestBlocks, TestWorld};
use mcrs_voxel::{BlockPos, BlockStateId};
use std::sync::LazyLock;

pub static BLOCKS: LazyLock<TestBlocks> = LazyLock::new(TestBlocks::new);
pub static TABLES: LazyLock<Tables> = LazyLock::new(|| Tables::new(BLOCKS.table.clone()));
pub static TYPES: LazyLock<PathTypeTable> = LazyLock::new(|| {
    special::table(&TABLES.collision, Some(BLOCKS.water))
        .expect("flags cover every collision state")
});
pub static SPECIAL: LazyLock<Special> =
    LazyLock::new(|| Special::new().expect("every special state fits the collision table"));

pub fn floor(y: i32, state: BlockStateId) -> TestWorld {
    let mut world = TestWorld::new();
    world.fill(BlockPos::new(-3, y, -3), BlockPos::new(3, y, 3), state);
    world
}
