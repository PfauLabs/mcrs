use core::any::type_name;

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Has;
use bevy_ecs::query::QueryData;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block::entity_in_water;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity::BodyRotation;
use mcrs_minecraft_engine_entity_motion::Kinematics;
use mcrs_minecraft_engine_entity_motion::Travel;
use mcrs_minecraft_engine_entity_motion::entity_dimensions;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_mob_attributes::attribute_value;
use mcrs_minecraft_engine_section::DimensionView;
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
use mcrs_minecraft_pathfind::PathFlags;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_volume::BlockVolume;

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
    pub(crate) health: Option<&'static Health>,
    pub(crate) attack_target: Option<&'static AttackTarget>,
    kind: Option<&'static EntityType>,
    key: Option<&'static EntityUuid>,
    kinematics: Option<Kinematics>,
    travel: Option<&'static Travel>,
    head_limits: Option<&'static HeadLimits>,
    pub(crate) attributes: Option<&'static Attributes>,
    malus: Option<&'static MalusTable>,
    path_flags: Option<&'static PathFlags>,
    dying: Has<Dying>,
    held: Has<MotionHold>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MissingPart(pub(crate) &'static str);

fn part<T>(held: Option<T>) -> Result<T, MissingPart> {
    held.ok_or(MissingPart(type_name::<T>()))
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct WalkerFacts<'a> {
    pub(crate) key: EntityUuid,
    pub(crate) size: Dimensions,
    pub(crate) head_limits: HeadLimits,
    pub(crate) state: BodyState,
    pub(crate) orientation: OrientationState,
    pub(crate) malus: Option<&'a MalusTable>,
    pub(crate) path_flags: PathFlags,
    pub(crate) floats: bool,
    pub(crate) step_height: f32,
    pub(crate) movement_speed: f64,
    pub(crate) follow_range: f64,
    pub(crate) alive: bool,
    pub(crate) held: bool,
}

impl SensesItem<'_, '_> {
    pub(crate) fn facts(
        &self,
        definitions: Option<&BlockDefinitions>,
        blocks: &DimensionView<'_>,
    ) -> Result<WalkerFacts<'_>, MissingPart> {
        let kinematics = part(self.kinematics.as_ref())?;
        let size = part(entity_dimensions(*part(self.kind)?, self.attributes))?;
        let state = kinematics.state();
        let path_flags = self.path_flags.copied().unwrap_or_default();
        let floats = path_flags.contains(PathFlags::WATER_SURFACE)
            && definitions.is_some_and(|definitions| {
                let bounds = Aabb::of_entity(state.position, size.width, size.height);
                entity_in_water(definitions, bounds.min, bounds.max, |at| {
                    blocks.block(at).ok()
                })
            });
        Ok(WalkerFacts {
            key: *part(self.key)?,
            size,
            head_limits: self.head_limits.copied().unwrap_or_default(),
            state,
            orientation: kinematics
                .orientation()
                .ok_or(MissingPart(type_name::<BodyRotation>()))?,
            malus: self.malus,
            path_flags,
            floats,
            step_height: attribute_value(self.attributes, Attribute::StepHeight) as f32,
            movement_speed: attribute_value(self.attributes, Attribute::MovementSpeed),
            follow_range: attribute_value(self.attributes, Attribute::FollowRange),
            alive: !self.dying,
            held: self.held
                || self
                    .travel
                    .is_some_and(|travel| travel.state() == TravelState::Closed),
        })
    }
}
