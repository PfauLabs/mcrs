use crate::Category;
use crate::ClimbRule;
use crate::StuckIgnore;
use mcrs_minecraft_collision_shape::InsideEffect;
use mcrs_minecraft_pose::Dimensions;

const LIFETIME: u32 = 6000;
const FLUID_JUMP: f64 = 0.04_f32 as f64;
const SINKER_FLUID_JUMP: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionRow {
    pub category: Category,
    pub dimensions: Dimensions,
    pub gravity: f64,
    pub stuck_ignore: StuckIgnore,
    pub powder_snow_needs_inside: bool,
    pub powder_snow_solid: bool,
    pub block_bounce_factor: f32,
    pub climb: ClimbRule,
    pub fluid_jump: f64,
    pub pushed_by_current: bool,
    pub lifetime: Option<u32>,
    pub head_yaw_limit: Option<f32>,
}

impl MotionRow {
    #[must_use]
    pub fn living(category: Category, dimensions: Dimensions) -> Self {
        Self {
            category,
            dimensions,
            gravity: 0.08,
            stuck_ignore: StuckIgnore::None,
            powder_snow_needs_inside: true,
            powder_snow_solid: false,
            block_bounce_factor: 1.0,
            climb: ClimbRule::Block,
            fluid_jump: FLUID_JUMP,
            pushed_by_current: true,
            lifetime: None,
            head_yaw_limit: None,
        }
    }

    #[must_use]
    pub fn other(category: Category, dimensions: Dimensions, gravity: f64) -> Self {
        Self {
            category,
            dimensions,
            gravity,
            stuck_ignore: StuckIgnore::One(InsideEffect::SweetBerryBush),
            powder_snow_needs_inside: false,
            powder_snow_solid: false,
            block_bounce_factor: 0.8,
            climb: ClimbRule::Block,
            fluid_jump: FLUID_JUMP,
            pushed_by_current: true,
            lifetime: None,
            head_yaw_limit: None,
        }
    }

    #[must_use]
    pub fn sinking(self) -> Self {
        Self {
            fluid_jump: SINKER_FLUID_JUMP,
            ..self
        }
    }

    #[must_use]
    pub fn zombie() -> Self {
        Self::living(
            Category::Walker,
            Dimensions::scalable(0.6, 1.95).with_eye_height(1.74),
        )
        .sinking()
    }

    #[must_use]
    pub fn item(dimensions: Dimensions) -> Self {
        Self::other(Category::Item, dimensions, 0.04)
    }

    #[must_use]
    pub fn falling_block(dimensions: Dimensions) -> Self {
        Self {
            powder_snow_solid: true,
            ..Self::other(Category::FallingBlock, dimensions, 0.04)
        }
    }

    #[must_use]
    pub fn primed_tnt(dimensions: Dimensions) -> Self {
        Self::other(Category::PrimedTnt, dimensions, 0.04)
    }

    #[must_use]
    pub fn experience_orb(dimensions: Dimensions) -> Self {
        Self {
            lifetime: Some(LIFETIME),
            ..Self::other(Category::ExperienceOrb, dimensions, 0.03)
        }
    }
}
