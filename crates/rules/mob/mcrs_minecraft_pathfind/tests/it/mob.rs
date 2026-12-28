use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_pathfind::MobInputs;
use mcrs_minecraft_physics_fixtures::TestFixture;

pub fn mob(position: DVec3) -> MobInputs {
    MobInputs::new(
        TestFixture::query_entity(position),
        Aabb::of_entity(position, 0.6, 1.95),
        0.6,
        1.95,
    )
}
