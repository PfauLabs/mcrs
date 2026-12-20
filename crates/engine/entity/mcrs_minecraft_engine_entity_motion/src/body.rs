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
pub struct BodyStart {
    pub body: BodyState,
    pub orientation: OrientationState,
    pub travel: TravelState,
    pub gait: GaitState,
    pub no_gravity: bool,
}

impl BodyStart {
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

pub fn spawn_server_body(
    mut entity: EntityCommands,
    key: EntityUuid,
    entity_type: EntityType,
    start: BodyStart,
) {
    entity.insert((key, entity_type));
    spawn_body(entity, entity_type, start);
}

pub fn spawn_body(mut entity: EntityCommands, entity_type: EntityType, start: BodyStart) {
    let parts = (
        Body { state: start.body },
        NoGravity {
            state: start.no_gravity,
        },
        Travel {
            state: start.travel,
        },
        Rest {
            state: RestState::Awake,
        },
        StepOutcome {
            path: MovePath::at(start.body.position),
            ..StepOutcome::default()
        },
    );
    let living = motion_row(entity_type).is_some_and(|row| row.category.is_living());
    if living {
        let orientation = Orientation {
            state: start.orientation,
        };
        entity.insert_if_new((parts, orientation, Gait { state: start.gait }));
    } else {
        entity.insert_if_new(parts);
    }
}
