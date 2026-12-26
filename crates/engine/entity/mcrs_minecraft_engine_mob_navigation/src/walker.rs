use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Has;
use bevy_ecs::query::QueryData;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::Orientation;
use mcrs_minecraft_engine_entity_motion::Travel;
use mcrs_minecraft_engine_entity_motion::body_dimensions;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::HeadLimits;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_pose::Dimensions;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Walker {
    pub(crate) mob: Entity,
    pub(crate) senses: Senses,
    pub(crate) navigation: &'static mut Navigation,
    pub(crate) walk: &'static mut PathWalk,
    pub(crate) control: &'static mut MobControl,
    pub(crate) steering: &'static mut Steering,
}

#[derive(QueryData)]
pub(crate) struct Senses {
    kind: &'static EntityType,
    head_limits: &'static HeadLimits,
    key: &'static EntityUuid,
    body: &'static Body,
    travel: &'static Travel,
    orientation: &'static Orientation,
    attributes: &'static Attributes,
    malus: Option<&'static MalusTable>,
    dying: Has<Dying>,
    held: Has<MotionHold>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct WalkerBody<'a> {
    pub(crate) key: EntityUuid,
    pub(crate) size: Dimensions,
    pub(crate) head_limits: HeadLimits,
    pub(crate) body: &'a BodyState,
    pub(crate) orientation: OrientationState,
    pub(crate) malus: Option<&'a MalusTable>,
    pub(crate) step_height: f32,
    pub(crate) movement_speed: f64,
    pub(crate) follow_range: f64,
    pub(crate) alive: bool,
    pub(crate) held: bool,
}

impl SensesItem<'_, '_> {
    pub(crate) fn body(&self) -> Option<WalkerBody<'_>> {
        let attributes = self.attributes.instances();
        Some(WalkerBody {
            key: *self.key,
            size: body_dimensions(*self.kind, Some(self.attributes))?,
            head_limits: *self.head_limits,
            body: self.body.state(),
            orientation: *self.orientation.state(),
            malus: self.malus,
            step_height: attributes.value_or_default(Attribute::StepHeight) as f32,
            movement_speed: attributes.value_or_default(Attribute::MovementSpeed),
            follow_range: attributes.value_or_default(Attribute::FollowRange),
            alive: !self.dying,
            held: self.held || self.travel.state() == TravelState::Closed,
        })
    }
}
