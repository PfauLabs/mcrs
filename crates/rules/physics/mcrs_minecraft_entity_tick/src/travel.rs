use glam::DVec3;
use mcrs_minecraft_trig as trig;
use mcrs_minecraft_trig::Sine;

use crate::MoveOutcome;
use crate::Mover;
use crate::MoverKind;
use crate::fluid;
use crate::move_entity;
use crate::move_entity::friction_below;
use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::intersects;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::ShapeClass;
use mcrs_minecraft_collision_shape::normalized;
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

const FLUID_ACCELERATION: f32 = 0.02;

const WATER_DRAG: f32 = 0.8;

const FLUID_LEAP: f32 = 0.3;

const FLUID_STEP: f32 = 0.6;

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidTravel {
    pub jump_threshold: f64,
}

pub fn travel<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    input: &TravelInput<'_>,
    body: &mut BodyState,
    scratch: &mut Scratch,
) -> MoveOutcome {
    if let Some(fluid) = &input.mover.fluid
        && (body.fluid.in_water() || body.fluid.in_lava())
    {
        return travel_in_fluid(view, input, fluid, body, scratch);
    }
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
    let climb = climb(view, input.climb_rule, input.wall_contact, body.position);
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
    let (outcome, gravity) = move_own(view, input, body, scratch);
    if (body.flags.horizontal_collision || input.jump)
        && (input.climbs_powder_snow
            || self::climb(view, input.climb_rule, input.wall_contact, body.position).is_some())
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

fn move_own<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    input: &TravelInput<'_>,
    body: &mut BodyState,
    scratch: &mut Scratch,
) -> (MoveOutcome, f64) {
    let velocity = body.velocity;
    let slow_falling = input.effects.slow_falling;
    let mover = Mover {
        gravity: effective_gravity(input.mover.gravity, slow_falling, velocity.y),
        ..*input.mover
    };
    let outcome = move_entity::move_entity(view, &mover, body, MoverKind::Own, velocity, scratch);
    let gravity = effective_gravity(input.mover.gravity, slow_falling, body.velocity.y);
    (outcome, gravity)
}

fn travel_in_fluid<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    input: &TravelInput<'_>,
    fluid: &FluidTravel,
    body: &mut BodyState,
    scratch: &mut Scratch,
) -> MoveOutcome {
    let start = *body;
    let in_water = start.fluid.in_water();
    let FluidMotion { acceleration, drag } = if in_water {
        water_motion(input, start.flags.on_ground)
    } else {
        FluidMotion {
            acceleration: FLUID_ACCELERATION,
            drag: 0.5,
        }
    };
    accelerate(body, input.input, acceleration, input.yaw);
    let (outcome, gravity) = move_own(view, input, body, scratch);
    if in_water
        && body.flags.horizontal_collision
        && climb(view, input.climb_rule, input.wall_contact, body.position).is_some()
    {
        body.velocity.y = CLIMB_UP;
    }
    let deep_in_lava = !in_water && start.fluid.lava_height > fluid.jump_threshold;
    let vertical: f32 = if deep_in_lava { 0.5 } else { 0.8 };
    body.velocity *= DVec3::new(f64::from(drag), f64::from(vertical), f64::from(drag));
    if !deep_in_lava {
        sink(&mut body.velocity.y, gravity, start.velocity.y);
    }
    if !in_water {
        body.velocity.y -= gravity / 4.0;
    }
    if input.jump
        && body.flags.horizontal_collision
        && leaves_fluid(view, input.mover, start.position.y, body, scratch)
    {
        body.velocity.y = f64::from(FLUID_LEAP);
    }
    outcome
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FluidMotion {
    acceleration: f32,
    drag: f32,
}

fn water_motion(input: &TravelInput<'_>, on_ground: bool) -> FluidMotion {
    let efficiency = input.attributes.water_movement_efficiency as f32;
    let efficiency = if on_ground {
        efficiency
    } else {
        efficiency * 0.5
    };
    let efficiency = efficiency.max(0.0);
    FluidMotion {
        acceleration: FLUID_ACCELERATION + (input.speed - FLUID_ACCELERATION) * efficiency,
        drag: WATER_DRAG + (0.546_000_06 - WATER_DRAG) * efficiency,
    }
}

fn sink(vertical: &mut f64, gravity: f64, start: f64) {
    if gravity == 0.0 {
        return;
    }
    let sunk = *vertical - gravity / 16.0;
    *vertical = if start <= 0.0 && (*vertical - 0.005).abs() >= 0.003 && sunk.abs() < 0.003 {
        -0.003
    } else {
        sunk
    };
}

fn leaves_fluid<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    mover: &Mover,
    start_y: f64,
    body: &BodyState,
    scratch: &mut Scratch,
) -> bool {
    let climbed = body.position.y - start_y;
    let rise = body.velocity.y + f64::from(FLUID_STEP) - climbed;
    let shift = DVec3::new(body.velocity.x, rise, body.velocity.z);
    let bounds = Aabb::of_entity(body.position, mover.width, mover.height).translate(shift);
    !fluid::overlaps_fluid(view, &bounds)
        && !intersects(
            view,
            &mover.query_entity(body),
            bounds,
            &mut scratch.entities,
        )
}

pub fn effective_gravity(gravity: f64, slow_falling: bool, vertical: f64) -> f64 {
    if slow_falling && vertical <= 0.0 {
        gravity.min(0.01)
    } else {
        gravity
    }
}

pub fn ground_friction<W: CollisionWorld, B: EntityColliders>(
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
        vector = normalized(vector);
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

pub(crate) fn climb<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    rule: ClimbRule,
    wall_contact: bool,
    position: DVec3,
) -> Option<Climb> {
    match rule {
        ClimbRule::Block => climbable(view, position),
        ClimbRule::Wall => wall_contact.then_some(Climb::Other),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Climb {
    Scaffolding,
    Other,
}

pub fn climbable<W: CollisionWorld, B: EntityColliders>(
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
