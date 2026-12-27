use bevy_ecs::prelude::Has;
use bevy_ecs::query::QueryData;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::HitRecord;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::Travel;
use mcrs_minecraft_engine_entity_motion::body_dimensions;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_mob_ai::CombatFacts;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_pathfind::MalusTable;

const HURT_BY_TICKS: u64 = 100;

#[derive(QueryData)]
pub(crate) struct Senses {
    key: &'static EntityUuid,
    kind: &'static EntityType,
    attributes: Option<&'static Attributes>,
    body: &'static Body,
    travel: Option<&'static Travel>,
    pub(crate) age: &'static Age,
    dying: Has<Dying>,
    held: Has<MotionHold>,
    hits: Option<&'static HitRecord>,
    attack_target: Option<&'static AttackTarget>,
    anger: Option<&'static Anger>,
    malus: Option<&'static MalusTable>,
}

pub(crate) struct Sensed<'a> {
    pub(crate) key: EntityUuid,
    pub(crate) eye_height: f32,
    width: f32,
    height: f32,
    pub(crate) body: &'a BodyState,
    pub(crate) alive: bool,
    pub(crate) held: bool,
    pub(crate) hits: Option<&'a HitRecordState>,
    pub(crate) malus: Option<&'a MalusTable>,
}

impl SensesItem<'_, '_> {
    pub(crate) fn sensed(&self) -> Option<Sensed<'_>> {
        let size = body_dimensions(*self.kind, self.attributes)?;
        Some(Sensed {
            key: *self.key,
            eye_height: size.eye_height,
            width: size.width,
            height: size.height,
            body: self.body.state(),
            alive: !self.dying,
            held: self.held
                || self
                    .travel
                    .is_some_and(|travel| travel.state() == TravelState::Closed),
            hits: self.hits.map(HitRecord::state),
            malus: self.malus,
        })
    }

    pub(crate) fn combat_facts(
        &self,
        sensed: &Sensed<'_>,
        difficulty: Difficulty,
        now: u64,
    ) -> CombatFacts {
        CombatFacts {
            bounds: Aabb::of_body(sensed.body.position, sensed.width, sensed.height),
            follow_range: self.attributes.map_or(
                Attribute::FollowRange.definition().default,
                |attributes| {
                    attributes
                        .instances()
                        .value_or_default(Attribute::FollowRange)
                },
            ),
            difficulty,
            attack_target: self.attack_target.and_then(|target| target.get()),
            hurt_by: self
                .hits
                .and_then(HitRecord::hurt_by)
                .filter(|hurt_by| now.saturating_sub(hurt_by.tick) <= HURT_BY_TICKS),
            angry_at: self.anger.and_then(|anger| anger.target),
        }
    }
}
