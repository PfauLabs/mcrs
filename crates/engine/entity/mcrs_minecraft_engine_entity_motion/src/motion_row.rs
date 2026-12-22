use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Category;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_pose::Dimensions;

#[must_use]
pub fn motion_row(entity_type: EntityType) -> Option<MotionRow> {
    match entity_type {
        EntityType::Player => None,
        EntityType::Zombie => Some(MotionRow::zombie()),
        EntityType::ArmorStand => Some(MotionRow::armor_stand()),
        _ => EntityTypeData::of(entity_type).and_then(type_row),
    }
}

#[must_use]
pub fn moves_as_living(entity_type: EntityType) -> bool {
    motion_row(entity_type).is_some_and(|row| row.category.is_living())
}

fn type_row(data: &EntityTypeData) -> Option<MotionRow> {
    let dimensions = Dimensions::scalable(data.width, data.height).with_eye_height(data.eye_height);
    let row = match data.entity_type {
        EntityType::Item => MotionRow::item(dimensions),
        EntityType::FallingBlock => MotionRow::falling_block(dimensions),
        EntityType::Tnt => MotionRow::primed_tnt(dimensions),
        EntityType::ExperienceOrb => MotionRow::experience_orb(dimensions),
        _ if data.is_living() => MotionRow {
            head_yaw_limit: data.mob().map(|mob| mob.head_yaw_limit),
            ..MotionRow::living(Category::Walker, dimensions)
        },
        _ => return None,
    };
    Some(row)
}
