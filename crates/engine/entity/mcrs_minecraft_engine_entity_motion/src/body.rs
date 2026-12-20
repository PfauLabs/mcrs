use bevy_ecs::component::Component;
use bevy_ecs::system::EntityCommands;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::TravelState;

use crate::motion_row::motion_row;

#[derive(Component, Debug, PartialEq)]
#[require(Age = Age::new(0))]
pub struct Body {
    state: BodyState,
}

impl Body {
    #[must_use]
    pub const fn state(&self) -> &BodyState {
        &self.state
    }

    pub(crate) fn step(&mut self) -> &mut BodyState {
        &mut self.state
    }
}

#[derive(Component, Debug, PartialEq)]
pub struct Orientation {
    state: OrientationState,
}

impl Orientation {
    #[must_use]
    pub const fn state(&self) -> &OrientationState {
        &self.state
    }

    pub(crate) fn step(&mut self) -> &mut OrientationState {
        &mut self.state
    }
}

#[derive(Component, Debug, PartialEq, Eq)]
pub struct NoGravity {
    state: bool,
}

impl NoGravity {
    #[must_use]
    pub const fn get(&self) -> bool {
        self.state
    }

    pub(crate) fn set(&mut self, state: bool) {
        self.state = state;
    }
}

#[derive(Component, Debug, PartialEq, Eq)]
pub struct Travel {
    state: TravelState,
}

impl Travel {
    #[must_use]
    pub const fn state(&self) -> TravelState {
        self.state
    }
}

#[derive(Component, Debug, PartialEq)]
pub struct Gait {
    state: GaitState,
}

impl Gait {
    #[must_use]
    pub const fn state(&self) -> &GaitState {
        &self.state
    }

    pub(crate) fn step(&mut self) -> &mut GaitState {
        &mut self.state
    }
}

#[derive(Component, Debug, PartialEq)]
pub struct Rest {
    state: RestState,
}

impl Rest {
    #[must_use]
    pub const fn state(&self) -> &RestState {
        &self.state
    }

    pub(crate) fn step(&mut self) -> &mut RestState {
        &mut self.state
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LifelessStart {
    pub body: BodyState,
    pub travel: TravelState,
    pub no_gravity: bool,
}

impl LifelessStart {
    #[must_use]
    pub fn new(body: BodyState) -> Self {
        Self {
            body,
            travel: TravelState::default(),
            no_gravity: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LivingStart {
    pub body: BodyState,
    pub orientation: OrientationState,
    pub travel: TravelState,
    pub gait: GaitState,
    pub no_gravity: bool,
}

impl LivingStart {
    #[must_use]
    pub fn new(body: BodyState) -> Self {
        Self {
            body,
            orientation: OrientationState::default(),
            travel: TravelState::default(),
            gait: GaitState::default(),
            no_gravity: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyStart {
    Living(LivingStart),
    Lifeless(LifelessStart),
}

impl From<LivingStart> for BodyStart {
    fn from(start: LivingStart) -> Self {
        Self::Living(start)
    }
}

impl From<LifelessStart> for BodyStart {
    fn from(start: LifelessStart) -> Self {
        Self::Lifeless(start)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartKind {
    Living,
    Lifeless,
}

impl StartKind {
    #[must_use]
    pub fn of(entity_type: EntityType) -> Self {
        if motion_row(entity_type).is_some_and(|row| row.category.is_living()) {
            Self::Living
        } else {
            Self::Lifeless
        }
    }

    pub fn check(self, entity_type: EntityType) -> Result<(), BodyStartError> {
        match (self, Self::of(entity_type)) {
            (Self::Living, Self::Living) | (Self::Lifeless, Self::Lifeless) => Ok(()),
            (Self::Living, Self::Lifeless) => Err(BodyStartError::NeedsLifeless(entity_type)),
            (Self::Lifeless, Self::Living) => Err(BodyStartError::NeedsLiving(entity_type)),
        }
    }
}

impl BodyStart {
    const fn kind(&self) -> StartKind {
        match self {
            Self::Living(_) => StartKind::Living,
            Self::Lifeless(_) => StartKind::Lifeless,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BodyStartError {
    #[error("the type {0:?} is living and takes a living start")]
    NeedsLiving(EntityType),
    #[error("the type {0:?} is not living and takes a lifeless start")]
    NeedsLifeless(EntityType),
}

pub fn spawn_server_body(
    mut entity: EntityCommands,
    key: EntityUuid,
    entity_type: EntityType,
    start: impl Into<BodyStart>,
) -> Result<(), BodyStartError> {
    let start = start.into();
    start.kind().check(entity_type)?;
    entity.insert((key, entity_type));
    spawn_body(entity, entity_type, start)
}

pub fn spawn_body(
    mut entity: EntityCommands,
    entity_type: EntityType,
    start: impl Into<BodyStart>,
) -> Result<(), BodyStartError> {
    let start = start.into();
    start.kind().check(entity_type)?;
    match start {
        BodyStart::Living(start) => {
            let parts = body_parts(start.body, start.travel, start.no_gravity);
            let orientation = Orientation {
                state: start.orientation,
            };
            entity.insert_if_new((parts, orientation, Gait { state: start.gait }));
        }
        BodyStart::Lifeless(start) => {
            entity.insert_if_new(body_parts(start.body, start.travel, start.no_gravity));
        }
    }
    Ok(())
}

fn body_parts(
    body: BodyState,
    travel: TravelState,
    no_gravity: bool,
) -> (Body, NoGravity, Travel, Rest, StepOutcome) {
    (
        Body { state: body },
        NoGravity { state: no_gravity },
        Travel { state: travel },
        Rest {
            state: RestState::Awake,
        },
        StepOutcome {
            path: MovePath::at(body.position),
            ..StepOutcome::default()
        },
    )
}
