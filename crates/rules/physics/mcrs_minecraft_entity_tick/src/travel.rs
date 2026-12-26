use glam::DVec3;
use mcrs_minecraft_trig as trig;
use mcrs_minecraft_trig::Sine;

use crate::MoveOutcome;
use crate::Mover;
use crate::MoverKind;
use crate::move_body;
use crate::move_body::friction_below;
use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::ShapeClass;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::ClimbRule;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_motion_state::MoveInput;

const CLIMB_SPEED: f32 = 0.15;

const CLIMB_UP: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TravelInput<'a> {
    pub mover: &'a Mover,
    pub attributes: &'a MotionAttributes,
    pub effects: &'a MotionEffects,
    pub input: MoveInput,
    pub speed: f32,
    pub air_speed: f32,
    pub yaw: f32,
    pub jump: bool,
    pub omnidirectional: bool,
    pub climbs_powder_snow: bool,
    pub climb_rule: ClimbRule,
    pub wall_contact: bool,
    pub player: bool,
}

pub fn travel<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    input: &TravelInput<'_>,
    body: &mut BodyState,
    scratch: &mut Scratch,
) -> MoveOutcome {
    let on_ground = body.flags.on_ground;
    let ground_friction = ground_friction(view, body, input.attributes.friction_modifier as f32);
    let speed = if on_ground {
        if f64::from(ground_friction) > 0.6 {
            let cube = ground_friction * ground_friction * ground_friction;
            input.speed * (0.216_000_02_f32 / cube)
        } else {
            input.speed
        }
    } else {
        input.air_speed
    };
    accelerate(body, input.input, speed, input.yaw);
    let climb = match input.climb_rule {
        ClimbRule::Block => climbable(view, body.position),
        ClimbRule::Wall => input.wall_contact.then_some(Climb::Other),
        ClimbRule::Never => None,
    };
    if let Some(block) = climb {
        let limit = f64::from(CLIMB_SPEED);
        body.velocity.x = body.velocity.x.clamp(-limit, limit);
        body.velocity.z = body.velocity.z.clamp(-limit, limit);
        body.velocity.y = body.velocity.y.max(-limit);
        if input.player && input.mover.shift && body.velocity.y < 0.0 && block != Climb::Scaffolding
        {
            body.velocity.y = 0.0;
        }
        body.fall_distance = 0.0;
    }
    let velocity = body.velocity;
    let slow_falling = input.effects.slow_falling;
    let mover = Mover {
        gravity: effective_gravity(input.mover.gravity, slow_falling, velocity.y),
        ..*input.mover
    };
    let outcome = move_body::move_body(view, &mover, body, MoverKind::Own, velocity, scratch);
    let gravity = effective_gravity(input.mover.gravity, slow_falling, body.velocity.y);
    if (climb.is_some() || input.climbs_powder_snow)
        && (body.flags.horizontal_collision || input.jump)
    {
        body.velocity.y = CLIMB_UP;
    }
    body.velocity.y = match input.effects.levitation {
        Some(level) => {
            let target = 0.05 * (f64::from(level) + 1.0);
            body.velocity.y + (target - body.velocity.y) * 0.2
        }
        None => body.velocity.y - gravity,
    };
    let air_drag = input.attributes.air_drag_modifier as f32;
    let horizontal_air = modifier(0.91, air_drag);
    let vertical_air = if input.omnidirectional {
        horizontal_air
    } else {
        modifier(0.98, air_drag)
    };
    let horizontal = f64::from(ground_friction * horizontal_air);
    body.velocity.x *= horizontal;
    body.velocity.z *= horizontal;
    body.velocity.y *= f64::from(vertical_air);
    outcome
}

pub fn effective_gravity(gravity: f64, slow_falling: bool, vertical: f64) -> f64 {
    if slow_falling && vertical <= 0.0 {
        gravity.min(0.01)
    } else {
        gravity
    }
}

pub fn ground_friction<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    body: &BodyState,
    friction_modifier: f32,
) -> f32 {
    if body.flags.on_ground {
        modifier(
            friction_below(view.world, &view.tables.collision, body),
            friction_modifier,
        )
    } else {
        1.0
    }
}

pub fn modifier(factor: f32, modifier: f32) -> f32 {
    (1.0 - (1.0 - factor) * modifier).clamp(0.0, 1.0)
}

pub(crate) fn accelerate(body: &mut BodyState, input: MoveInput, speed: f32, yaw: f32) {
    let mut vector = DVec3::new(
        f64::from(input.sideways),
        f64::from(input.vertical),
        f64::from(input.forward),
    );
    let squared = vector.length_squared();
    if squared < 1.0e-7 {
        return;
    }
    if squared > 1.0 {
        let length = squared.sqrt();
        vector = if length < f64::from(1.0e-5_f32) {
            DVec3::ZERO
        } else {
            vector / length
        };
    }
    vector *= f64::from(speed);
    let angle = trig::radians_from_degrees(yaw);
    let sin = f64::from(Sine::Nearest.sin(angle));
    let cos = f64::from(Sine::Nearest.cos(angle));
    body.velocity += DVec3::new(
        vector.x * cos - vector.z * sin,
        vector.y,
        vector.z * cos + vector.x * sin,
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Climb {
    Scaffolding,
    Other,
}

pub fn climbable<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    position: DVec3,
) -> Option<Climb> {
    let block = view
        .tables
        .collision
        .state(state_at(view.world, block_at(position)));
    if !block.flags.contains(BlockFlags::CLIMBABLE) {
        return None;
    }
    Some(match block.class {
        ShapeClass::Scaffolding { .. } => Climb::Scaffolding,
        _ => Climb::Other,
    })
}
