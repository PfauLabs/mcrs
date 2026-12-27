use core::any::type_name;

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Has;
use bevy_ecs::query::QueryData;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::Orientation;
use mcrs_minecraft_engine_entity_motion::Travel;
use mcrs_minecraft_engine_entity_motion::body_dimensions;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_mob::AttackTarget;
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
    pub(crate) drive: Option<(
        &'static mut PathWalk,
        &'static mut MobControl,
        &'static mut Steering,
    )>,
}

#[derive(QueryData)]
pub(crate) struct Senses {
    health: Option<&'static Health>,
    attack_target: Option<&'static AttackTarget>,
    kind: Option<&'static EntityType>,
    key: Option<&'static EntityUuid>,
    body: Option<&'static Body>,
    orientation: Option<&'static Orientation>,
    travel: Option<&'static Travel>,
    head_limits: Option<&'static HeadLimits>,
    attributes: Option<&'static Attributes>,
    malus: Option<&'static MalusTable>,
    dying: Has<Dying>,
    held: Has<MotionHold>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MissingPart(pub(crate) &'static str);

fn part<T>(held: Option<T>) -> Result<T, MissingPart> {
    held.ok_or(MissingPart(type_name::<T>()))
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct WalkerBody<'a> {
    pub(crate) key: EntityUuid,
    pub(crate) size: Dimensions,
    pub(crate) health_above_third: Option<f32>,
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
    pub(crate) fn body(&self) -> Result<WalkerBody<'_>, MissingPart> {
        let attribute = |attribute: Attribute| {
            self.attributes
                .map_or(attribute.definition().default, |attributes| {
                    attributes.instances().value_or_default(attribute)
                })
        };
        Ok(WalkerBody {
            key: *part(self.key)?,
            size: part(body_dimensions(*part(self.kind)?, self.attributes))?,
            health_above_third: self
                .attack_target
                .and_then(|target| target.get())
                .and(self.health)
                .map(|health| {
                    health.state().health - attribute(Attribute::MaxHealth) as f32 * 0.33
                }),
            head_limits: self.head_limits.copied().unwrap_or_default(),
            body: part(self.body)?.state(),
            orientation: *part(self.orientation)?.state(),
            malus: self.malus,
            step_height: attribute(Attribute::StepHeight) as f32,
            movement_speed: attribute(Attribute::MovementSpeed),
            follow_range: attribute(Attribute::FollowRange),
            alive: !self.dying,
            held: self.held
                || self
                    .travel
                    .is_some_and(|travel| travel.state() == TravelState::Closed),
        })
    }
}
