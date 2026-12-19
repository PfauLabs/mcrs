use glam::DVec3;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::{BodyState, MotionAttributes, MotionEffects};
use mcrs_minecraft_pose::Pose;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerState {
    pub key: EntityUuid,
    pub body: BodyState,
    pub pose: Pose,
    pub jump_delay: u8,
    pub sprint_timer: u8,
    pub jump_timer: u8,
    pub shift0: bool,
    pub jump0: bool,
    pub forward0: f32,
    pub sprint0: bool,
    pub flight0: bool,
    pub crouching: bool,
    pub swimming: bool,
    pub item_use: ItemUse,
    pub attributes: MotionAttributes,
    pub walking_speed: WalkingSpeed,
    pub sneaking_speed: SneakingSpeed,
    pub sprint_speed: SprintSpeed,
    pub effects: MotionEffects,
    pub may_fly: bool,
    pub flight_speed: f32,
    pub in_powder_snow0: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemUse {
    pub using: bool,
    pub speed_multiplier: f32,
    pub permits_sprint: bool,
}

impl Default for ItemUse {
    fn default() -> Self {
        Self {
            using: false,
            speed_multiplier: 0.2,
            permits_sprint: false,
        }
    }
}

impl ItemUse {
    #[must_use]
    pub const fn slows(&self) -> bool {
        self.using && !self.permits_sprint
    }
}

impl PlayerState {
    #[must_use]
    pub fn new(position: DVec3) -> Self {
        Self {
            body: BodyState {
                position,
                ..BodyState::default()
            },
            flight_speed: 0.05,
            ..Self::default()
        }
    }

    pub fn query_entity(&self) -> QueryEntity {
        QueryEntity {
            key: self.key,
            position: self.body.position,
            fall_distance: self.body.fall_distance,
            shift: self.shift0,
            powder_snow_solid: false,
            walks_on_powder_snow: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkingSpeed(pub f64);

impl Default for WalkingSpeed {
    fn default() -> Self {
        Self(f64::from(0.1_f32))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SneakingSpeed(pub f64);

impl Default for SneakingSpeed {
    fn default() -> Self {
        Self(0.3)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SprintSpeed(pub f64);

impl Default for SprintSpeed {
    fn default() -> Self {
        Self(f64::from(0.1_f32) * (1.0 + f64::from(0.3_f32)))
    }
}
