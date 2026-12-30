use glam::DVec3;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::EFFECT_OFFSET;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_entity_tick::entity_offset_block;
use mcrs_minecraft_entity_tick::speed_factor;
use mcrs_minecraft_entity_tick::travel;
use mcrs_minecraft_entity_tick::travel::modifier;
use mcrs_minecraft_motion_state::BodyState;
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
pub fn observed_velocity<W: CollisionWorld, B: EntityColliders>(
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
    let end = BodyState {
        position: start.body.position + observation.displacement,
        flags,
        support: observation.end_support,
        ..BodyState::default()
    };
    let efficiency = Some(start.attributes.movement_efficiency as f32);
    let speed = f64::from(speed_factor(view.world, table, &end, efficiency));
    let friction_modifier = start.attributes.friction_modifier as f32;
    let ground = travel::ground_friction(view, &start.body, friction_modifier);
    let air_drag = start.attributes.air_drag_modifier as f32;
    let horizontal = f64::from(ground * modifier(0.91, air_drag));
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
    let effect = entity_offset_block(view.world, table, &end, EFFECT_OFFSET);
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
