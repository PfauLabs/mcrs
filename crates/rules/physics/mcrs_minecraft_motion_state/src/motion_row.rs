use crate::Category;
use crate::StuckIgnore;
use mcrs_minecraft_collision_shape::InsideEffect;
use mcrs_minecraft_entity_kind::{EntitySize, HeadLimits, is_living};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::Dimensions;

const LIFETIME: u32 = 6000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionRow {
    pub category: Category,
    pub dimensions: Dimensions,
    pub gravity: f64,
    pub stuck_ignore: StuckIgnore,
    pub powder_snow_needs_inside: bool,
    pub powder_snow_solid: bool,
    pub block_bounce_factor: f32,
    pub lifetime: Option<u32>,
    pub head_yaw_limit: Option<f32>,
}

impl MotionRow {
    fn living(category: Category, dimensions: Dimensions) -> Self {
        Self {
            category,
            dimensions,
            gravity: 0.08,
            stuck_ignore: StuckIgnore::None,
            powder_snow_needs_inside: true,
            powder_snow_solid: false,
            block_bounce_factor: 1.0,
            lifetime: None,
            head_yaw_limit: None,
        }
    }

    fn other(category: Category, dimensions: Dimensions, gravity: f64) -> Self {
        Self {
            category,
            dimensions,
            gravity,
            stuck_ignore: StuckIgnore::One(InsideEffect::SweetBerryBush),
            powder_snow_needs_inside: false,
            powder_snow_solid: false,
            block_bounce_factor: 0.8,
            lifetime: None,
            head_yaw_limit: None,
        }
    }

    fn item(dimensions: Dimensions) -> Self {
        Self::other(Category::Item, dimensions, 0.04)
    }

    fn falling_block(dimensions: Dimensions) -> Self {
        Self {
            powder_snow_solid: true,
            ..Self::other(Category::FallingBlock, dimensions, 0.04)
        }
    }

    fn primed_tnt(dimensions: Dimensions) -> Self {
        Self::other(Category::PrimedTnt, dimensions, 0.04)
    }

    fn experience_orb(dimensions: Dimensions) -> Self {
        Self {
            lifetime: Some(LIFETIME),
            ..Self::other(Category::ExperienceOrb, dimensions, 0.03)
        }
    }
}

#[must_use]
pub fn motion_row(entity_type: EntityType) -> Option<MotionRow> {
    let size = EntitySize::of(entity_type);
    let dimensions = Dimensions::scalable(size.width, size.height).with_eye_height(size.eye_height);
    let row = match entity_type {
        EntityType::Player => return None,
        EntityType::Item => MotionRow::item(dimensions),
        EntityType::FallingBlock => MotionRow::falling_block(dimensions),
        EntityType::Tnt => MotionRow::primed_tnt(dimensions),
        EntityType::ExperienceOrb => MotionRow::experience_orb(dimensions),
        _ if is_living(entity_type) => MotionRow {
            stuck_ignore: living_stuck_ignore(entity_type),
            head_yaw_limit: HeadLimits::of(entity_type).map(|limits| limits.head_yaw_limit),
            ..MotionRow::living(Category::Walker, dimensions)
        },
        _ => return None,
    };
    Some(row)
}

#[must_use]
pub fn moves_as_living(entity_type: EntityType) -> bool {
    motion_row(entity_type).is_some_and(|row| row.category.is_living())
}

fn living_stuck_ignore(entity_type: EntityType) -> StuckIgnore {
    match entity_type {
        EntityType::Spider | EntityType::CaveSpider => StuckIgnore::One(InsideEffect::Cobweb),
        _ => StuckIgnore::None,
    }
}
