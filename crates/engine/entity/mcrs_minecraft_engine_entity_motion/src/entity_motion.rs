use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::Mut;
use glam::DVec3;
use mcrs_minecraft_engine_entity::BodyRotation;
use mcrs_minecraft_engine_entity::FallDistance;
use mcrs_minecraft_engine_entity::Rotation;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity::Velocity;
use mcrs_minecraft_engine_entity_data::insert_kind;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::MoveFlags;
use mcrs_minecraft_motion_state::OnGround;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_voxel::BlockPos;

use crate::motion_row::moves_as_living;

#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
#[require(
    Transform,
    Velocity,
    OnGround,
    FallDistance,
    Age = Age::new(0),
    NoGravity = NoGravity(false),
    Travel = Travel { state: TravelState::default() },
    Rest = Rest { state: RestState::Awake }
)]
pub struct Contacts {
    horizontal_collision: bool,
    vertical_collision: bool,
    below_collision: bool,
    minor_collision: bool,
    support: Option<BlockPos>,
    support_missed: bool,
    stuck: DVec3,
}

const fn body_state(
    transform: &Transform,
    velocity: &Velocity,
    on_ground: &OnGround,
    fall_distance: &FallDistance,
    contacts: &Contacts,
) -> BodyState {
    BodyState {
        position: transform.translation,
        velocity: velocity.0,
        flags: MoveFlags {
            on_ground: on_ground.0,
            horizontal_collision: contacts.horizontal_collision,
            vertical_collision: contacts.vertical_collision,
            below_collision: contacts.below_collision,
            minor_collision: contacts.minor_collision,
        },
        support: contacts.support,
        support_missed: contacts.support_missed,
        fall_distance: fall_distance.0,
        stuck: contacts.stuck,
    }
}

#[must_use]
pub const fn orientation_state(transform: &Transform, body: &BodyRotation) -> OrientationState {
    OrientationState {
        yaw: transform.rotation.yaw(),
        pitch: transform.rotation.pitch(),
        head_yaw: body.head_yaw,
        body_yaw: body.body_yaw,
    }
}

pub(crate) struct OrientationComponents {
    pub(crate) look: Rotation,
    pub(crate) body: BodyRotation,
}

pub(crate) fn orientation_components(state: &OrientationState) -> OrientationComponents {
    OrientationComponents {
        look: Rotation::new(state.yaw, state.pitch),
        body: BodyRotation {
            head_yaw: state.head_yaw,
            body_yaw: state.body_yaw,
        },
    }
}

pub(crate) struct MotionValues {
    position: DVec3,
    velocity: Velocity,
    on_ground: OnGround,
    fall_distance: FallDistance,
    contacts: Contacts,
}

pub(crate) fn motion_components(state: &BodyState) -> MotionValues {
    MotionValues {
        position: state.position,
        velocity: Velocity(state.velocity),
        on_ground: OnGround(state.flags.on_ground),
        fall_distance: FallDistance(state.fall_distance),
        contacts: Contacts {
            horizontal_collision: state.flags.horizontal_collision,
            vertical_collision: state.flags.vertical_collision,
            below_collision: state.flags.below_collision,
            minor_collision: state.flags.minor_collision,
            support: state.support,
            support_missed: state.support_missed,
            stuck: state.stuck,
        },
    }
}

#[derive(QueryData)]
pub struct Kinematics {
    transform: &'static Transform,
    velocity: &'static Velocity,
    on_ground: &'static OnGround,
    fall_distance: &'static FallDistance,
    contacts: &'static Contacts,
    body_rotation: Option<&'static BodyRotation>,
}

impl KinematicsItem<'_, '_> {
    #[must_use]
    pub const fn state(&self) -> BodyState {
        body_state(
            self.transform,
            self.velocity,
            self.on_ground,
            self.fall_distance,
            self.contacts,
        )
    }

    #[must_use]
    pub const fn look(&self) -> Rotation {
        self.transform.rotation
    }

    #[must_use]
    pub fn orientation(&self) -> Option<OrientationState> {
        self.body_rotation
            .map(|body| orientation_state(self.transform, body))
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct KinematicsMut {
    transform: &'static mut Transform,
    velocity: &'static mut Velocity,
    on_ground: &'static mut OnGround,
    fall_distance: &'static mut FallDistance,
    contacts: &'static mut Contacts,
}

impl KinematicsMutItem<'_, '_> {
    pub(crate) fn state(&self) -> BodyState {
        body_state(
            &self.transform,
            &self.velocity,
            &self.on_ground,
            &self.fall_distance,
            &self.contacts,
        )
    }

    pub(crate) fn orientation(&self, body: &BodyRotation) -> OrientationState {
        orientation_state(&self.transform, body)
    }

    pub(crate) fn is_changed(&self) -> bool {
        self.transform.is_changed()
            || self.velocity.is_changed()
            || self.on_ground.is_changed()
            || self.fall_distance.is_changed()
            || self.contacts.is_changed()
    }

    pub(crate) fn is_moved(&self) -> bool {
        self.transform.is_changed() && !self.is_added()
    }

    pub(crate) fn is_added(&self) -> bool {
        self.contacts.is_added()
    }

    pub(crate) fn store(&mut self, next: &BodyState) {
        let MotionValues {
            position,
            velocity,
            on_ground,
            fall_distance,
            contacts,
        } = motion_components(next);
        if self.transform.translation.to_array().map(f64::to_bits)
            != position.to_array().map(f64::to_bits)
        {
            self.transform.translation = position;
        }
        if self.velocity.to_array().map(f64::to_bits) != velocity.to_array().map(f64::to_bits) {
            *self.velocity = velocity;
        }
        self.on_ground.set_if_neq(on_ground);
        if self.fall_distance.0.to_bits() != fall_distance.0.to_bits() {
            *self.fall_distance = fall_distance;
        }
        self.contacts.set_if_neq(contacts);
    }

    pub(crate) fn store_orientation(
        &mut self,
        mut body: Mut<'_, BodyRotation>,
        next: &OrientationState,
    ) {
        let OrientationComponents {
            look: rotation,
            body: next_body,
        } = orientation_components(next);
        let look = self.transform.rotation;
        if [look.yaw(), look.pitch()].map(f32::to_bits) != [next.yaw, next.pitch].map(f32::to_bits)
        {
            self.transform.rotation = rotation;
        }
        if [body.head_yaw, body.body_yaw].map(f32::to_bits)
            != [next.head_yaw, next.body_yaw].map(f32::to_bits)
        {
            *body = next_body;
        }
    }
}

#[derive(Component, Debug, PartialEq, Eq)]
pub struct NoGravity(pub bool);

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

pub fn spawn_server_entity(
    mut entity: EntityCommands,
    key: EntityUuid,
    entity_type: EntityType,
    start: BodyStart,
) {
    insert_motion(entity.reborrow(), entity_type, start);
    entity.insert((key, entity_type));
    insert_kind(entity, entity_type);
}

pub fn insert_motion(mut entity: EntityCommands, entity_type: EntityType, start: BodyStart) {
    let living = moves_as_living(entity_type);
    let OrientationComponents { look, body } = orientation_components(&start.orientation);
    let rotation = if living { look } else { Rotation::default() };
    let MotionValues {
        position,
        velocity,
        on_ground,
        fall_distance,
        contacts,
    } = motion_components(&start.body);
    entity.insert((
        Transform {
            translation: position,
            rotation,
        },
        velocity,
        on_ground,
        fall_distance,
        contacts,
        NoGravity(start.no_gravity),
        Travel {
            state: start.travel,
        },
        StepOutcome {
            path: MovePath::at(start.body.position),
            ..StepOutcome::default()
        },
    ));
    if living {
        entity.insert((body, Gait { state: start.gait }));
    }
}

type MotionAndTransform = (
    Transform,
    Velocity,
    OnGround,
    FallDistance,
    Contacts,
    NoGravity,
    Travel,
    Rest,
    StepOutcome,
    BodyRotation,
    Gait,
);

pub fn remove_transform_and_motion(mut entity: EntityCommands) {
    entity.try_remove::<MotionAndTransform>();
}
