use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::{Category, MotionRow};
use mcrs_minecraft_pose::Dimensions;

fn dimensions(entity_type: EntityType) -> Dimensions {
    let size = EntitySize::of(entity_type);
    Dimensions::scalable(size.width, size.height).with_eye_height(size.eye_height)
}

#[must_use]
pub fn armor_stand_row() -> MotionRow {
    MotionRow::living(Category::Walker, dimensions(EntityType::ArmorStand))
}

#[must_use]
pub fn zombie_row() -> MotionRow {
    MotionRow::living(Category::Walker, dimensions(EntityType::Zombie))
}

#[must_use]
pub fn item_row() -> MotionRow {
    MotionRow::item(dimensions(EntityType::Item))
}

#[must_use]
pub fn falling_block_row() -> MotionRow {
    MotionRow::falling_block(dimensions(EntityType::FallingBlock))
}

#[must_use]
pub fn primed_tnt_row() -> MotionRow {
    MotionRow::primed_tnt(dimensions(EntityType::Tnt))
}

#[must_use]
pub fn experience_orb_row() -> MotionRow {
    MotionRow::experience_orb(dimensions(EntityType::ExperienceOrb))
}
