use glam::DVec3;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::EFFECT_OFFSET;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_entity_tick::body_offset_block;
use mcrs_minecraft_entity_tick::fluid;
use mcrs_minecraft_entity_tick::speed_factor;
use mcrs_minecraft_entity_tick::travel;
use mcrs_minecraft_entity_tick::travel::modifier;
use mcrs_minecraft_motion_state::Body;
use mcrs_minecraft_motion_state::MoveFlags;
use mcrs_minecraft_player_motion_state::PlayerState;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Observation {
    pub displacement: DVec3,
    pub end_flags: MoveFlags,
    pub end_support: Option<BlockPos>,
    pub flight: bool,
    pub jump: bool,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VelocityCandidates {
    values: [DVec3; 3],
    count: usize,
    pub vertical_known: bool,
}

impl VelocityCandidates {
    #[must_use]
    pub fn as_slice(&self) -> &[DVec3] {
        self.values.get(..self.count).unwrap_or(&[])
    }
}

#[must_use]
pub fn observed_velocity<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    start: &PlayerState,
    observation: &Observation,
) -> VelocityCandidates {
    let table = &view.tables.collision;
    let flags = observation.end_flags;
    let clips: &[(bool, bool)] = if flags.horizontal_collision {
        &[(true, false), (false, true), (true, true)]
    } else {
        &[(false, false)]
    };
    let end = Body {
        position: start.body.position + observation.displacement,
        flags,
        support: observation.end_support,
        ..Body::default()
    };
    let efficiency = Some(start.attributes.movement_efficiency as f32);
    let speed = f64::from(speed_factor(view.world, table, &end, efficiency));
    let friction_modifier = start.attributes.friction_modifier as f32;
    let ground = travel::ground_friction(view, &start.body, friction_modifier);
    let air_drag = start.attributes.air_drag_modifier as f32;
    let in_water = !observation.flight && start.body.in_water;
    let in_lava = !observation.flight && !in_water && start.body.in_lava;
    let horizontal = if in_water {
        let mut drag = if start.sprint0 {
            fluid::WATER_DRAG_SPRINT
        } else {
            fluid::WATER_DRAG_BASE
        };
        let mut water_eff = (start.attributes.water_movement_efficiency as f32).clamp(0.0, 1.0);
        if !start.body.flags.on_ground {
            water_eff *= 0.5;
        }
        if water_eff > 0.0 {
            drag += (fluid::LAND_WATER_DRAG_TARGET - drag) * water_eff;
        }
        if start.effects.dolphins_grace {
            drag = fluid::WATER_DRAG_DOLPHINS_GRACE;
        }
        f64::from(drag)
    } else if in_lava {
        fluid::LAVA_DRAG
    } else {
        f64::from(ground * modifier(0.91, air_drag))
    };
    let vertical_drag = f64::from(modifier(0.98, air_drag));
    let stuck = start.body.stuck.length_squared() > 1.0e-7;
    let delta = if stuck {
        DVec3::ZERO
    } else {
        observation.displacement
    };
    let mut vertical = if flags.vertical_collision {
        0.0
    } else {
        delta.y
    };
    let moved_vertical = vertical;
    let climbs = travel::climbable(view, start.body.position).is_some();
    if !stuck && climbs && (flags.horizontal_collision || observation.jump) {
        vertical = 0.2;
    }
    let vy = if observation.flight {
        0.6 * vertical
    } else if in_water {
        let is_falling = vertical <= 0.0;
        let damped = vertical * f64::from(fluid::WATER_DRAG_BASE);
        let gravity =
            travel::effective_gravity(start.attributes.gravity, start.effects.slow_falling, damped);
        fluid::fluid_falling_adjusted_y(gravity, is_falling, start.sprint0, damped)
    } else if in_lava {
        let eye_height = start.attributes.player_dimensions(start.pose).eye_height;
        let threshold = fluid::fluid_jump_threshold(eye_height);
        let gravity = travel::effective_gravity(
            start.attributes.gravity,
            start.effects.slow_falling,
            vertical,
        );
        let base_y = if start.body.lava_height <= threshold {
            let is_falling = vertical <= 0.0;
            let damped = vertical * f64::from(fluid::WATER_DRAG_BASE);
            fluid::fluid_falling_adjusted_y(gravity, is_falling, start.sprint0, damped)
        } else {
            vertical * fluid::LAVA_DRAG
        };
        if gravity != 0.0 {
            base_y - gravity / 4.0
        } else {
            base_y
        }
    } else {
        let y = if let Some(level) = start.effects.levitation {
            vertical + (0.05 * (f64::from(level) + 1.0) - vertical) * 0.2
        } else {
            let gravity = travel::effective_gravity(
                start.attributes.gravity,
                start.effects.slow_falling,
                moved_vertical,
            );
            vertical - gravity
        };
        y * vertical_drag
    };
    let effect = body_offset_block(view.world, table, &end, EFFECT_OFFSET);
    let slime = flags.on_ground
        && table
            .state(state_at(view.world, effect))
            .flags
            .contains(BlockFlags::SLIME)
        && vy.abs() < 0.1
        && !observation.shift;
    let mut values = [DVec3::ZERO; 3];
    for (value, &(clip_x, clip_z)) in values.iter_mut().zip(clips) {
        let ux = if clip_x { 0.0 } else { delta.x } * speed;
        let uz = if clip_z { 0.0 } else { delta.z } * speed;
        let mut vx = ux * horizontal;
        let mut vz = uz * horizontal;
        if slime {
            let factor = 0.4 + vy.abs() * 0.2;
            vx *= factor;
            vz *= factor;
        }
        *value = DVec3::new(vx, vy, vz);
    }
    VelocityCandidates {
        values,
        count: clips.len(),
        vertical_known: !(observation.flight && flags.vertical_collision),
    }
}
