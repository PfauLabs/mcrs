use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Category;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_pose::Dimensions;

#[must_use]
pub fn motion_row(entity_type: EntityType) -> Option<MotionRow> {
    match entity_type {
        EntityType::Player => None,
        EntityType::Item => Some(MotionRow::item()),
        EntityType::FallingBlock => Some(MotionRow::falling_block()),
        EntityType::Tnt => Some(MotionRow::primed_tnt()),
        EntityType::ExperienceOrb => Some(MotionRow::experience_orb()),
        EntityType::Zombie => Some(MotionRow::zombie()),
        EntityType::ArmorStand => Some(MotionRow::armor_stand()),
        _ => EntityTypeData::of(entity_type).map(|kind| {
            MotionRow::living(
                Category::Walker,
                Dimensions::scalable(kind.width, kind.height).with_eye_height(kind.eye_height),
            )
        }),
    }
}
