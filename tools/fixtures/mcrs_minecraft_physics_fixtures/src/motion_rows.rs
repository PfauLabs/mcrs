use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_pose::Dimensions;

fn dimensions(data: &EntityTypeData) -> Dimensions {
    Dimensions::scalable(data.width, data.height).with_eye_height(data.eye_height)
}

#[must_use]
pub fn item_row() -> MotionRow {
    MotionRow::item(dimensions(&EntityTypeData::ITEM))
}

#[must_use]
pub fn falling_block_row() -> MotionRow {
    MotionRow::falling_block(dimensions(&EntityTypeData::FALLING_BLOCK))
}

#[must_use]
pub fn primed_tnt_row() -> MotionRow {
    MotionRow::primed_tnt(dimensions(&EntityTypeData::TNT))
}

#[must_use]
pub fn experience_orb_row() -> MotionRow {
    MotionRow::experience_orb(dimensions(&EntityTypeData::EXPERIENCE_ORB))
}
