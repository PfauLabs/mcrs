use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::LavaCurrent;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;

use crate::MovePath;
use crate::RestState;

pub struct Moving<'a> {
    pub key: EntityUuid,
    pub kind: &'a MotionRow,
    pub body: &'a mut BodyState,
    pub age: u32,
    pub phase: u8,
    pub last_path: &'a mut MovePath,
    pub rest: &'a mut RestState,
    pub no_gravity: bool,
    pub lava_current: LavaCurrent,
    pub game_time: i64,
    pub living: Option<LivingMoving<'a>>,
}

pub struct LivingMoving<'a> {
    pub steering: Option<&'a Steering>,
    pub gait: &'a mut GaitState,
    pub orientation: &'a OrientationState,
    pub attributes: MotionAttributes,
    pub effects: MotionEffects,
    pub travel: TravelState,
    pub walks_on_powder_snow: bool,
    pub liveness: Liveness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Liveness {
    Alive,
    Dying,
}
