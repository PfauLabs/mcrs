use bevy_ecs::bundle::Bundle;
use bevy_ecs::component::Component;
use bevy_ecs::system::EntityCommands;
use glam::DVec3;
use mcrs_minecraft_engine_entity_data::insert_kind;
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
use mcrs_minecraft_motion_state::moves_as_living;

#[derive(Component, Debug, PartialEq)]
#[require(Age = Age::new(0))]
pub struct Body {
    state: BodyState,
}

impl Body {
    pub(crate) const fn new(state: BodyState) -> Self {
        Self { state }
    }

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
    pub(crate) const fn new(state: OrientationState) -> Self {
        Self { state }
    }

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

#[derive(Component, Debug, Default, PartialEq)]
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

    #[must_use]
    pub fn at(position: DVec3) -> Self {
        Self::new(BodyState {
            position,
            ..BodyState::default()
        })
    }
}

pub fn spawn_server_body(
    entity: EntityCommands,
    key: EntityUuid,
    entity_type: EntityType,
    start: BodyStart,
) {
    let body = (key, entity_type, moving_parts(start));
    if moves_as_living(entity_type) {
        insert_kind(entity, entity_type, (body, living_parts(start)));
    } else {
        insert_kind(entity, entity_type, body);
    }
}

pub fn spawn_body(mut entity: EntityCommands, entity_type: EntityType, start: BodyStart) {
    entity.insert_if_new(moving_parts(start));
    if moves_as_living(entity_type) {
        entity.insert_if_new(living_parts(start));
    }
}

#[must_use]
pub fn mob_body(uuid: EntityUuid, start: BodyStart) -> impl Bundle {
    (uuid, moving_parts(start), living_parts(start))
}

fn moving_parts(start: BodyStart) -> impl Bundle {
    (
        Body::new(start.body),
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
    )
}

fn living_parts(start: BodyStart) -> impl Bundle {
    (
        Orientation::new(start.orientation),
        Gait { state: start.gait },
    )
}
