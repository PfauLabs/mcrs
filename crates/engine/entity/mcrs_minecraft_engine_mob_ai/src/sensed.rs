use bevy_ecs::prelude::Has;
use bevy_ecs::query::QueryData;
use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::HitRecord;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::Orientation;
use mcrs_minecraft_engine_entity_motion::body_dimensions;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::HeadLimits;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_pose::Dimensions;

#[derive(QueryData)]
pub(crate) struct Senses {
    id: &'static MotionId,
    kind: &'static EntityType,
    head_limits: &'static HeadLimits,
    key: &'static EntityUuid,
    body: &'static Body,
    orientation: &'static Orientation,
    attributes: &'static Attributes,
    dying: Has<Dying>,
    hits: Option<&'static HitRecord>,
}

impl SensesItem<'_, '_> {
    pub(crate) fn sensed(&self) -> Option<Sensed<'_>> {
        Some(Sensed {
            id: self.id.0,
            key: *self.key,
            size: body_dimensions(*self.kind, Some(self.attributes))?,
            head_limits: *self.head_limits,
            body: self.body.state(),
            orientation: self.orientation.state(),
            attributes: self.attributes.instances(),
            dying: self.dying,
            hits: self.hits.map(HitRecord::state),
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sensed<'a> {
    pub(crate) id: EntityId,
    pub(crate) key: EntityUuid,
    pub(crate) size: Dimensions,
    pub(crate) head_limits: HeadLimits,
    pub(crate) body: &'a BodyState,
    pub(crate) orientation: &'a OrientationState,
    pub(crate) attributes: &'a AttributeInstances,
    pub(crate) dying: bool,
    pub(crate) hits: Option<&'a HitRecordState>,
}

impl Sensed<'_> {
    pub(crate) fn is_alive(&self) -> bool {
        !self.dying
    }
}
