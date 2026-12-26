use bevy_ecs::prelude::Has;
use bevy_ecs::query::QueryData;
use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::HitRecord;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::Travel;
use mcrs_minecraft_engine_entity_motion::body_dimensions;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_pathfind::MalusTable;

#[derive(QueryData)]
pub(crate) struct Senses {
    id: &'static MotionId,
    key: &'static EntityUuid,
    kind: &'static EntityType,
    attributes: &'static Attributes,
    body: &'static Body,
    travel: &'static Travel,
    pub(crate) age: &'static Age,
    dying: Has<Dying>,
    held: Has<MotionHold>,
    hits: Option<&'static HitRecord>,
    malus: Option<&'static MalusTable>,
}

pub(crate) struct Sensed<'a> {
    pub(crate) id: EntityId,
    pub(crate) key: EntityUuid,
    pub(crate) eye_height: f32,
    pub(crate) body: &'a BodyState,
    pub(crate) alive: bool,
    pub(crate) held: bool,
    pub(crate) hits: Option<&'a HitRecordState>,
    pub(crate) malus: Option<&'a MalusTable>,
}

impl SensesItem<'_, '_> {
    pub(crate) fn sensed(&self) -> Option<Sensed<'_>> {
        Some(Sensed {
            id: self.id.0,
            key: *self.key,
            eye_height: body_dimensions(*self.kind, Some(self.attributes))?.eye_height,
            body: self.body.state(),
            alive: !self.dying,
            held: self.held || self.travel.state() == TravelState::Closed,
            hits: self.hits.map(HitRecord::state),
            malus: self.malus,
        })
    }
}
