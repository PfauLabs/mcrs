use glam::DVec2;
use mcrs_minecraft_entity_kind::{HeadLimits, is_living};
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_trig as trig;

use crate::body_turn;
use crate::client_entity::ClientEntity;
use crate::living::Living;
use crate::motion::Motion;
use crate::synced_data::{BodyData, SyncedData};
use crate::walk::{self, BABY_WALK_SCALE};

#[cfg_attr(feature = "bevy", derive(bevy_ecs::schedule::SystemSet))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientEntityTick;

pub fn tick_entity(
    entity: &ClientEntity,
    motion: &mut Motion,
    age: &mut Age,
    living: Option<&mut Living>,
    data: &SyncedData,
    tick_speed: f32,
) {
    motion.previous = motion.current;
    if entity.is_simulated() {
        age.advance();
        return;
    }
    motion.current = motion.interpolation.step(motion.current, tick_speed);
    age.advance();
    if let Some(living) = living {
        tick_living(entity, motion, living, data);
    }
    motion.previous.yaw = unwrap_towards(motion.previous.yaw, motion.current.yaw);
}

fn tick_living(entity: &ClientEntity, motion: &Motion, living: &mut Living, data: &SyncedData) {
    if !is_living(entity.kind) {
        return;
    }
    living.hurt_time = living.hurt_time.saturating_sub(1);
    if data.is_dying() {
        living.death_time = living.death_time.saturating_add(1);
    }
    living.previous_head_yaw = living.head_yaw;
    living.previous_body_yaw = living.body_yaw;
    living.head_yaw = living.head_turn.step(living.head_yaw);

    let movement = motion.movement();
    let horizontal = DVec2::new(movement.x, movement.z);
    if data.is_dying() {
        living.walk.stop();
    } else {
        let factor = walk::target_factor(entity.kind, data.pose);
        let target = walk::target_speed(horizontal.length() as f32, factor);
        let scale = if data.baby { BABY_WALK_SCALE } else { 1.0 };
        living.walk.advance(target, scale);
    }

    let rolled_up = data.body == BodyData::RolledUp(true);
    if !rolled_up && let Some(limits) = HeadLimits::of(entity.kind) {
        let turn = living.body_turn.follow(
            motion.current.yaw,
            living.head_yaw,
            living.body_yaw,
            horizontal,
            limits.head_yaw_limit,
        );
        living.body_yaw = turn.body_yaw;
        living.head_yaw = turn.head_yaw;
    } else if !rolled_up {
        living.body_yaw =
            body_turn::follow_movement(motion.current.yaw, living.body_yaw, horizontal);
    }

    living.previous_head_yaw = unwrap_towards(living.previous_head_yaw, living.head_yaw);
    living.previous_body_yaw = unwrap_towards(living.previous_body_yaw, living.body_yaw);
    if rolled_up {
        living.head_yaw += trig::wrap_degrees(living.body_yaw - living.head_yaw);
    }
}

fn unwrap_towards(angle: f32, reference: f32) -> f32 {
    reference - trig::wrap_degrees(reference - angle)
}
