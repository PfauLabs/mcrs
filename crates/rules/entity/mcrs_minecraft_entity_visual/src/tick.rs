use glam::DVec2;
use mcrs_minecraft_entity::Life;
use mcrs_minecraft_trig as trig;

use crate::body_turn;
use crate::client_entity::ClientEntity;
use crate::living::Living;
use crate::motion::{Age, Motion};
use crate::synced_data::SyncedData;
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
        age.0 = age.0.saturating_add(1);
        return;
    }
    motion.current = motion.interpolation.step(motion.current, tick_speed);
    age.0 = age.0.saturating_add(1);
    if let Some(living) = living {
        tick_living(entity, motion, living, data);
    }
    motion.previous.yaw = unwrap_towards(motion.previous.yaw, motion.current.yaw);
}

fn tick_living(entity: &ClientEntity, motion: &Motion, living: &mut Living, data: &SyncedData) {
    let Some(type_data) = entity.type_data() else {
        return;
    };
    living.hurt_time = living.hurt_time.saturating_sub(1);
    living.advance_swing();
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
        let factor = walk::target_factor(type_data, data.pose);
        let target = walk::target_speed(horizontal.length() as f32, factor);
        let scale = if data.baby { BABY_WALK_SCALE } else { 1.0 };
        living.walk.advance(target, scale);
    }

    match type_data.life {
        Life::Mob(mob) => {
            let turn = living.body_turn.follow(
                motion.current.yaw,
                living.head_yaw,
                living.body_yaw,
                horizontal,
                mob.head_yaw_limit,
            );
            living.body_yaw = turn.body_yaw;
            living.head_yaw = turn.head_yaw;
        }
        Life::Living => {
            living.body_yaw =
                body_turn::follow_movement(motion.current.yaw, living.body_yaw, horizontal);
        }
        _ => {}
    }

    living.previous_head_yaw = unwrap_towards(living.previous_head_yaw, living.head_yaw);
    living.previous_body_yaw = unwrap_towards(living.previous_body_yaw, living.body_yaw);
}

fn unwrap_towards(angle: f32, reference: f32) -> f32 {
    reference - trig::wrap_degrees(reference - angle)
}
