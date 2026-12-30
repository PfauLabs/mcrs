use glam::{DVec2, DVec3};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_entity_kind::{HeadLimits, LivingKind, has_kind};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{Baby, ShownHealth};
use mcrs_minecraft_motion_state::{Age, Rotation, Transform};
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_trig as trig;

use crate::body_turn;
use crate::client_entity::is_simulated;
use crate::living::Living;
use crate::motion::Motion;
use crate::walk::{self, BABY_WALK_SCALE};

#[cfg_attr(feature = "bevy", derive(bevy_ecs::schedule::SystemSet))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientEntityTick;

pub struct LivingTick<'a> {
    pub living: &'a mut Living,
    pub pose: Pose,
    pub baby: Baby,
    pub health: ShownHealth,
}

#[must_use]
pub fn tick_entity(
    kind: EntityType,
    current: Transform,
    motion: &mut Motion,
    age: &mut Age,
    living: Option<LivingTick<'_>>,
    tick_speed: f32,
) -> Transform {
    motion.previous = current;
    if is_simulated(kind) {
        age.advance();
        return current;
    }
    let next = motion.interpolation.step(current, tick_speed);
    age.advance();
    if let Some(living) = living {
        tick_living(kind, &next, motion.movement(&next), living);
    }
    motion.previous.rotation = Rotation::from_look(Look {
        yaw: unwrap_towards(current.rotation.yaw(), next.rotation.yaw()),
        pitch: current.rotation.pitch(),
    });
    next
}

fn tick_living(kind: EntityType, current: &Transform, movement: DVec3, tick: LivingTick<'_>) {
    if !has_kind(kind) {
        return;
    }
    let LivingTick {
        living,
        pose,
        baby,
        health,
    } = tick;
    living.hurt_time = living.hurt_time.saturating_sub(1);
    if health.is_dying() {
        living.death_time = living.death_time.saturating_add(1);
    }
    living.previous_head_yaw = living.head_yaw;
    living.previous_body_yaw = living.body_yaw;
    living.head_yaw = living.head_turn.step(living.head_yaw);

    let horizontal = DVec2::new(movement.x, movement.z);
    if health.is_dying() {
        living.walk.stop();
    } else {
        let factor = walk::target_factor(kind, pose);
        let target = walk::target_speed(horizontal.length() as f32, factor);
        let scale = if baby.0 { BABY_WALK_SCALE } else { 1.0 };
        living.walk.advance(target, scale);
    }

    if let Some(limits) = HeadLimits::of(kind) {
        let turn = living.body_turn.follow(
            current.rotation.yaw(),
            living.head_yaw,
            living.body_yaw,
            horizontal,
            limits.head_yaw_limit,
        );
        living.body_yaw = turn.body_yaw;
        living.head_yaw = turn.head_yaw;
    } else if LivingKind::of(kind).is_some() {
        living.body_yaw =
            body_turn::follow_movement(current.rotation.yaw(), living.body_yaw, horizontal);
    }

    living.previous_head_yaw = unwrap_towards(living.previous_head_yaw, living.head_yaw);
    living.previous_body_yaw = unwrap_towards(living.previous_body_yaw, living.body_yaw);
}

fn unwrap_towards(angle: f32, reference: f32) -> f32 {
    reference - trig::wrap_degrees(reference - angle)
}
