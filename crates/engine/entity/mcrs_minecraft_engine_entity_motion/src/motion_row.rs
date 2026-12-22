use mcrs_minecraft_entity_kind::{EntitySize, HeadLimits, LivingKind};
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
        _ => type_row(entity_type),
    }
}

#[must_use]
pub fn moves_as_living(entity_type: EntityType) -> bool {
    motion_row(entity_type).is_some_and(|row| row.category.is_living())
}

fn type_row(entity_type: EntityType) -> Option<MotionRow> {
    let size = EntitySize::of(entity_type);
    let dimensions = Dimensions::scalable(size.width, size.height).with_eye_height(size.eye_height);
    let row = match entity_type {
        EntityType::Item => MotionRow::item(dimensions),
        EntityType::FallingBlock => MotionRow::falling_block(dimensions),
        EntityType::Tnt => MotionRow::primed_tnt(dimensions),
        EntityType::ExperienceOrb => MotionRow::experience_orb(dimensions),
        _ if LivingKind::of(entity_type).is_some() => MotionRow {
            head_yaw_limit: HeadLimits::of(entity_type).map(|limits| limits.head_yaw_limit),
            ..MotionRow::living(Category::Walker, dimensions)
        },
        _ => return None,
    };
    Some(row)
}
