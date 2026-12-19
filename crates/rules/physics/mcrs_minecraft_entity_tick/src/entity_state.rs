use mcrs_minecraft_entity_key::EntityUuid;

use crate::Liveness;
use crate::LivingMoving;
use crate::MovePath;
use crate::Moving;
use crate::Rest;
use mcrs_minecraft_motion_state::Body;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_motion_state::Orientation;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::Travel;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityState {
    pub key: EntityUuid,
    pub body: Body,
    pub gait: Option<GaitState>,
    pub orientation: Orientation,
    pub travel: Travel,
    pub no_gravity: bool,
    pub age: u32,
    pub phase: u8,
    pub rest: Rest,
    pub last_path: MovePath,
}

impl EntityState {
    #[must_use]
    pub fn living(key: EntityUuid, body: Body) -> Self {
        Self {
            gait: Some(GaitState::default()),
            ..Self::other(key, body)
        }
    }

    #[must_use]
    pub fn other(key: EntityUuid, body: Body) -> Self {
        Self {
            key,
            body,
            gait: None,
            orientation: Orientation::default(),
            travel: Travel::default(),
            no_gravity: false,
            age: 0,
            phase: 0,
            rest: Rest::Awake,
            last_path: MovePath::at(body.position),
        }
    }

    #[must_use]
    pub fn is_living(&self) -> bool {
        self.gait.is_some()
    }

    pub fn moving<'a>(
        &'a mut self,
        kind: &'a MotionRow,
        steering: Option<&'a Steering>,
        attributes: MotionAttributes,
        liveness: Liveness,
    ) -> Moving<'a> {
        Moving {
            key: self.key,
            kind,
            body: &mut self.body,
            age: self.age,
            phase: self.phase,
            last_path: &mut self.last_path,
            rest: &mut self.rest,
            no_gravity: self.no_gravity,
            living: self.gait.as_mut().map(|gait| LivingMoving {
                steering,
                gait,
                orientation: &self.orientation,
                attributes,
                effects: MotionEffects::default(),
                travel: self.travel,
                walks_on_powder_snow: false,
                liveness,
            }),
        }
    }
}
