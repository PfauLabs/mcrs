use glam::DVec2;
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_trig as trig;
use mcrs_minecraft_trig::Sine;

use crate::BlockAction;
use crate::Liveness;
use crate::LivingMoving;
use crate::MovePath;
use crate::Mover;
use crate::MoverKind;
use crate::Moving;
use crate::Physics;
use crate::RestState;
use crate::Side;
use crate::block_effects;
use crate::block_effects::EffectContext;
use crate::fluid::enter_fluids;
use crate::fluid::eyes_in_water;
use crate::move_entity::entity_offset_block;
use crate::move_entity::friction_below;
use crate::move_entity::move_entity;
use crate::open_air;
use crate::rest::same_bits;
use crate::travel;
use crate::travel::FluidTravel;
use crate::travel::TravelInput;
use mcrs_minecraft_collision_query::EntityCollider;
use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::intersects;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::CLIP;
use mcrs_minecraft_collision_shape::COLLISION;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::MOVEMENT_OFFSET;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_motion_row::Category;
use mcrs_minecraft_motion_row::MotionRow;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_motion_state::fluid_jump_threshold;

const DRAG: f32 = 0.98;
const GROUND_BOUNCE: DVec3 = DVec3::new(0.7, -0.5, 0.7);
const SMALL_SPEED: f64 = 0.003;
const JUMP_DELAY: u8 = 10;
const AIR_SPEED: f32 = 0.02;
const ITEM_STOP: f64 = 1.0e-6;
const ITEM_SYNC_CHANGE: f64 = 0.01;
const BUOYANT_DEPTH: f64 = 0.1_f32 as f64;
const WATER_SLOWDOWN: f64 = 0.99_f32 as f64;
const LAVA_SLOWDOWN: f64 = 0.95_f32 as f64;
const RISE: f64 = 5.0e-4_f32 as f64;
const TOP_RISE_SPEED: f64 = 0.06_f32 as f64;
const LAVA_HOP_RISE: f32 = 0.2;
const LAVA_HOP_SPREAD: f32 = 0.2;
const MOVED: f64 = 2.500_000_3e-7_f32 as f64;
const STABLE_TURN: f32 = 15.0;
const STABLE_TICKS: u8 = 10;
const LAST_STABLE_COUNT: u8 = 2 * STABLE_TICKS;

pub fn tick_entity<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    side: Side,
    mut moving: Moving<'_>,
    wake: bool,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> TickOutcome {
    let row = moving.kind;
    let cycle = row.category != Category::Item || item_moves(moving.age, moving.phase);
    if wake {
        *moving.rest = RestState::Awake;
    }
    if cycle && let RestState::Resting(state) = *moving.rest {
        *moving.body = state;
        return TickOutcome::default();
    }
    let before = *moving.body;
    let first_action = actions.len();
    let outcome = match row.category {
        Category::Walker | Category::Omnidirectional => {
            tick_living(view, side, &mut moving, actions, scratch)
        }
        Category::Item => tick_item(view, side, &mut moving, actions, scratch),
        Category::ExperienceOrb => tick_orb(view, side, &mut moving, actions, scratch),
        Category::PrimedTnt => tick_primed_tnt(view, side, &mut moving, actions, scratch),
        Category::FallingBlock => tick_falling_block(view, side, &mut moving, actions, scratch),
    };
    if cycle {
        let body = &*moving.body;
        let quiet = actions.len() == first_action
            && body.stuck == DVec3::ZERO
            && moving.living.as_ref().is_none_or(is_idle);
        let reference = match (row.category, *moving.rest) {
            (Category::Item, RestState::Candidate(state) | RestState::Resting(state)) => {
                Some(state)
            }
            (Category::Item, RestState::Awake) => None,
            _ => Some(before),
        };
        let fixed_point = quiet && reference.is_some_and(|state| same_bits(&state, body));
        *moving.rest = if fixed_point {
            RestState::Resting(*body)
        } else if row.category == Category::Item {
            RestState::Candidate(*body)
        } else {
            RestState::Awake
        };
    }
    outcome
}

fn is_idle(living: &LivingMoving<'_>) -> bool {
    living.gait.jump_delay == 0 && living.steering.is_none_or(Steering::is_still)
}

fn tick_living<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    side: Side,
    moving: &mut Moving<'_>,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> TickOutcome {
    let row = moving.kind;
    let Some(living) = moving.living.as_mut() else {
        return TickOutcome::default();
    };
    let body = &mut *moving.body;
    let attributes = living.attributes;
    let dimensions = row.dimensions.scaled(attributes.scale as f32);
    enter_fluids(view, row, dimensions, moving.lava_current, body);
    for component in [
        &mut body.velocity.x,
        &mut body.velocity.y,
        &mut body.velocity.z,
    ] {
        if component.abs() < SMALL_SPEED {
            *component = 0.0;
        }
    }
    let steering = living.steering.copied().unwrap_or_default();
    let omnidirectional = row.category == Category::Omnidirectional;
    let air_drag = attributes.air_drag_modifier as f32;
    let vertical_drag = if omnidirectional {
        travel::modifier(0.91, air_drag)
    } else {
        travel::modifier(DRAG, air_drag)
    };
    let mut mover = living_mover(
        moving.key,
        side,
        row,
        &attributes,
        living.walks_on_powder_snow,
        vertical_drag,
        dimensions,
    );
    jump_step(
        view,
        living,
        row.fluid_jump,
        &steering,
        dimensions.eye_height,
        body,
    );
    let gait = &mut *living.gait;
    let effects = living.effects;
    if effects.slow_falling || effects.levitation.is_some() {
        body.fall_distance = 0.0;
    }
    let start = body.position;
    let mut dy = 0.0;
    let dying = living.liveness == Liveness::Dying;
    if dying || living.travel == TravelState::Open {
        mover.gravity = if moving.no_gravity && !dying {
            0.0
        } else {
            attributes.gravity
        };
        let input = TravelInput {
            mover: &mover,
            attributes: &attributes,
            effects: &effects,
            input: steering.input,
            speed: steering.speed,
            air_speed: AIR_SPEED,
            yaw: living.orientation.yaw,
            jump: steering.jump,
            omnidirectional,
            climbs_powder_snow: gait.in_powder_snow && living.walks_on_powder_snow,
            climb_rule: row.climb,
            wall_contact: gait.climbing,
            player: false,
        };
        let moved = travel::travel(view, &input, body, scratch);
        dy = applied_dy(&moved.resolved, start, body.position);
    }
    let context = EffectContext {
        mover: &mover,
        stuck_ignore: row.stuck_ignore,
        powder_snow_needs_inside: row.powder_snow_needs_inside,
        path: MovePath {
            start,
            end: body.position,
        },
        dy,
        flying: false,
        updates_fall: true,
        weaving: effects.weaving,
    };
    block_effects::apply(view, &context, body, Some(gait), actions);
    gait.climbing = travel::climb(
        view,
        row.climb,
        body.flags.horizontal_collision,
        body.position,
    )
    .is_some();
    TickOutcome::default()
}

fn jump_step<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    living: &mut LivingMoving<'_>,
    fluid_jump: f64,
    steering: &Steering,
    eye_height: f32,
    body: &mut BodyState,
) {
    let gait = &mut *living.gait;
    gait.jump_delay = gait.jump_delay.saturating_sub(1);
    if !steering.jump {
        gait.jump_delay = 0;
        return;
    }
    let limit = if body.flags.on_ground {
        fluid_jump_threshold(eye_height)
    } else {
        0.0
    };
    if body.fluid.water_height.max(body.fluid.lava_height) > limit {
        body.velocity.y += fluid_jump;
    } else if body.flags.on_ground && gait.jump_delay == 0 {
        jump(
            view,
            body,
            living.attributes.jump_strength,
            living.effects.jump_boost,
            None,
        );
        gait.jump_delay = JUMP_DELAY;
    }
}

fn living_mover(
    key: EntityUuid,
    side: Side,
    row: &MotionRow,
    attributes: &MotionAttributes,
    walks_on_powder_snow: bool,
    vertical_drag: f32,
    dimensions: Dimensions,
) -> Mover {
    Mover {
        step_height: attributes.step_height as f32,
        restitution: attributes.bounciness,
        block_bounce_factor: row.block_bounce_factor,
        vertical_drag,
        movement_efficiency: Some(attributes.movement_efficiency as f32),
        powder_snow_solid: row.powder_snow_solid,
        walks_on_powder_snow,
        fluid: Some(FluidTravel {
            jump_threshold: fluid_jump_threshold(dimensions.eye_height),
        }),
        ..Mover::new(key, dimensions, side)
    }
}

pub fn jump<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    body: &mut BodyState,
    jump_strength: f64,
    jump_boost: Option<u8>,
    sprint_yaw: Option<f32>,
) {
    let table = &view.tables.collision;
    let mut factor = table
        .state(state_at(view.world, block_at(body.position)))
        .motion
        .jump_factor;
    if factor == 1.0 {
        let below = entity_offset_block(view.world, table, body, MOVEMENT_OFFSET);
        factor = table.state(state_at(view.world, below)).motion.jump_factor;
    }
    let boost = jump_boost.map_or(0.0, |level| 0.1_f32 * (f32::from(level) + 1.0));
    let power = f64::from((jump_strength as f32) * 1.0 * factor + boost);
    if power <= CLIP {
        return;
    }
    body.velocity.y = power.max(body.velocity.y);
    if let Some(yaw) = sprint_yaw {
        let angle = trig::radians_from_degrees(yaw);
        body.velocity += DVec3::new(
            -f64::from(Sine::Nearest.sin(angle)) * 0.2,
            0.0,
            f64::from(Sine::Nearest.cos(angle)) * 0.2,
        );
    }
}

fn tick_item<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    side: Side,
    moving: &mut Moving<'_>,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> TickOutcome {
    let start_velocity = moving.body.velocity;
    if step_in_open_air(view, side, moving, &mut scratch.entities) {
        return TickOutcome {
            needs_sync: item_needs_sync(start_velocity, moving.body),
            ..TickOutcome::default()
        };
    }
    let row = moving.kind;
    let mut mover = other_mover(side, moving);
    let moves = item_moves(moving.age, moving.phase);
    enter_fluids(view, row, row.dimensions, moving.lava_current, moving.body);
    let body = &mut *moving.body;
    let resting = body.flags.on_ground
        && body.velocity.x * body.velocity.x + body.velocity.z * body.velocity.z <= CLIP
        && !moves;
    let velocity_before_move = body.velocity;
    if !float(body) {
        body.velocity.y -= mover.gravity;
    }
    let mut outcome = TickOutcome::default();
    let mut dy = 0.0;
    if !resting {
        if side.applies_corrections() {
            let bounds =
                Aabb::of_entity(body.position, mover.width, mover.height).deflate(COLLISION);
            if intersects(
                view,
                &mover.query_entity(body),
                bounds,
                &mut scratch.entities,
            ) {
                mover.physics = Physics::Pass;
                outcome.stuck_in_block = true;
            }
        }
        let moved = move_step(view, &mover, moving, scratch);
        dy = moved.dy;
        outcome.bounced = moved.bounced;
    }
    apply_effects(view, &mover, moving, dy, actions);
    if !resting {
        drag_item(view, side, moving.body);
    }
    enter_fluids(view, row, row.dimensions, moving.lava_current, moving.body);
    outcome.needs_sync = item_needs_sync(velocity_before_move, moving.body);
    outcome
}

fn tick_orb<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    side: Side,
    moving: &mut Moving<'_>,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> TickOutcome {
    if step_in_open_air(view, side, moving, &mut scratch.entities) {
        return TickOutcome::default();
    }
    let row = moving.kind;
    let mover = other_mover(side, moving);
    enter_fluids(view, row, row.dimensions, moving.lava_current, moving.body);
    let body = &mut *moving.body;
    if body.fluid.in_water() && eyes_in_water(view, body.position, row.dimensions) {
        swim(body);
    } else {
        let bounds = Aabb::of_entity(body.position, mover.width, mover.height);
        if !intersects(
            view,
            &mover.query_entity(body),
            bounds,
            &mut scratch.entities,
        ) {
            body.velocity.y -= mover.gravity;
        }
    }
    let hops = in_lava(view, body.position);
    if hops {
        body.velocity = lava_hop(mover.key, moving.game_time);
    }
    let fall_velocity = body.velocity.y;
    let moved = move_step(view, &mover, moving, scratch);
    apply_effects(view, &mover, moving, moved.dy, actions);
    let body = &mut *moving.body;
    body.velocity *= ground_drag(view, body);
    if body.flags.below_collision && fall_velocity < -mover.gravity {
        body.velocity.y = -0.4 * fall_velocity;
    }
    TickOutcome {
        bounced: moved.bounced,
        needs_sync: hops,
        ..TickOutcome::default()
    }
}

fn tick_primed_tnt<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    side: Side,
    moving: &mut Moving<'_>,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> TickOutcome {
    if step_in_open_air(view, side, moving, &mut scratch.entities) {
        return TickOutcome::default();
    }
    let row = moving.kind;
    let mover = other_mover(side, moving);
    moving.body.velocity.y -= mover.gravity;
    let moved = move_step(view, &mover, moving, scratch);
    apply_effects(view, &mover, moving, moved.dy, actions);
    let body = &mut *moving.body;
    body.velocity *= f64::from(DRAG);
    if body.flags.on_ground {
        body.velocity *= GROUND_BOUNCE;
    }
    enter_fluids(view, row, row.dimensions, moving.lava_current, body);
    TickOutcome {
        bounced: moved.bounced,
        ..TickOutcome::default()
    }
}

fn tick_falling_block<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    side: Side,
    moving: &mut Moving<'_>,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> TickOutcome {
    if step_in_open_air(view, side, moving, &mut scratch.entities) {
        return TickOutcome::default();
    }
    let mover = other_mover(side, moving);
    moving.body.velocity.y -= mover.gravity;
    let moved = move_step(view, &mover, moving, scratch);
    apply_effects(view, &mover, moving, moved.dy, actions);
    let body = &mut *moving.body;
    let velocity_before_drag = body.velocity;
    let landed = body.flags.on_ground && side.applies_corrections();
    if landed {
        body.velocity *= GROUND_BOUNCE;
    }
    body.velocity *= f64::from(DRAG);
    TickOutcome {
        landed,
        bounced: moved.bounced,
        velocity_before_drag,
        ..TickOutcome::default()
    }
}

fn step_in_open_air<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    side: Side,
    moving: &mut Moving<'_>,
    scratch_entities: &mut Vec<EntityCollider>,
) -> bool {
    let open = side.has_authority() && open_air::in_open_air(view, moving, scratch_entities);
    if open {
        open_air::air_step(moving);
    }
    open
}

fn other_mover(side: Side, moving: &Moving<'_>) -> Mover {
    let row = moving.kind;
    Mover {
        block_bounce_factor: row.block_bounce_factor,
        gravity: if moving.no_gravity { 0.0 } else { row.gravity },
        powder_snow_solid: row.powder_snow_solid,
        ..Mover::new(moving.key, row.dimensions, side)
    }
}

struct MoveStep {
    dy: f64,
    bounced: bool,
}

fn move_step<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    mover: &Mover,
    moving: &mut Moving<'_>,
    scratch: &mut Scratch,
) -> MoveStep {
    let body = &mut *moving.body;
    let start = body.position;
    let velocity = body.velocity;
    let moved = move_entity(view, mover, body, MoverKind::Own, velocity, scratch);
    *moving.last_path = MovePath {
        start,
        end: body.position,
    };
    MoveStep {
        dy: applied_dy(&moved.resolved, start, body.position),
        bounced: moved.bounce.is_some(),
    }
}

fn apply_effects<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    mover: &Mover,
    moving: &mut Moving<'_>,
    dy: f64,
    actions: &mut Vec<BlockAction>,
) {
    let row = moving.kind;
    let context = EffectContext {
        mover,
        stuck_ignore: row.stuck_ignore,
        powder_snow_needs_inside: row.powder_snow_needs_inside,
        path: *moving.last_path,
        dy,
        flying: false,
        updates_fall: true,
        weaving: false,
    };
    block_effects::apply(view, &context, moving.body, None, actions);
}

fn float(body: &mut BodyState) -> bool {
    let slowdown = if body.fluid.water_height > BUOYANT_DEPTH {
        WATER_SLOWDOWN
    } else if body.fluid.lava_height > BUOYANT_DEPTH {
        LAVA_SLOWDOWN
    } else {
        return false;
    };
    body.velocity.x *= slowdown;
    body.velocity.z *= slowdown;
    if body.velocity.y < TOP_RISE_SPEED {
        body.velocity.y += RISE;
    }
    true
}

fn swim(body: &mut BodyState) {
    body.velocity.x *= WATER_SLOWDOWN;
    body.velocity.z *= WATER_SLOWDOWN;
    body.velocity.y = (body.velocity.y + RISE).min(TOP_RISE_SPEED);
}

fn in_lava<W: CollisionWorld, B: EntityColliders>(view: View<'_, W, B>, position: DVec3) -> bool {
    let flags = view
        .tables
        .collision
        .state(state_at(view.world, block_at(position)))
        .flags;
    flags.contains(BlockFlags::FLUID) && !flags.contains(BlockFlags::WATER)
}

fn lava_hop(key: EntityUuid, game_time: i64) -> DVec3 {
    let (_, low) = key.0.as_u64_pair();
    let mut random = LegacyRandom::new(low ^ game_time.cast_unsigned());
    let mut spread = || (random.next_f32() - random.next_f32()) * LAVA_HOP_SPREAD;
    let x = spread();
    let z = spread();
    DVec3::new(f64::from(x), f64::from(LAVA_HOP_RISE), f64::from(z))
}

fn drag_item<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    side: Side,
    body: &mut BodyState,
) {
    let ground = ground_drag(view, body);
    body.velocity *= DVec3::new(ground, f64::from(DRAG), ground);
    if body.flags.on_ground && body.velocity.y < 0.0 {
        body.velocity.y *= -0.5;
    }
    if body.flags.on_ground && matches!(side, Side::Server { .. } | Side::Viewer) {
        for component in [&mut body.velocity.x, &mut body.velocity.z] {
            if component.abs() <= ITEM_STOP {
                *component = 0.0;
            }
        }
    }
}

fn ground_drag<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    body: &BodyState,
) -> f64 {
    if body.flags.on_ground {
        f64::from(DRAG * friction_below(view.world, &view.tables.collision, body))
    } else {
        f64::from(DRAG)
    }
}

fn item_needs_sync(velocity_before_move: DVec3, body: &BodyState) -> bool {
    (body.velocity - velocity_before_move).length_squared() > ITEM_SYNC_CHANGE
        || body.fluid.in_water()
        || body.fluid.in_lava()
}

fn item_moves(age: u32, phase: u8) -> bool {
    age.wrapping_add(u32::from(phase)).is_multiple_of(4)
}

pub fn applied_dy(resolved: &DVec3, start: DVec3, end: DVec3) -> f64 {
    if start == end { 0.0 } else { resolved.y }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TickOutcome {
    pub landed: bool,
    pub stuck_in_block: bool,
    pub bounced: bool,
    pub needs_sync: bool,
    pub velocity_before_drag: DVec3,
}

pub fn turn_body(
    moved: DVec2,
    head_yaw_limit: f32,
    rotations: &mut OrientationState,
    gait: &mut GaitState,
) {
    if moved.length_squared() > MOVED {
        rotations.body_yaw = rotations.yaw;
        rotations.head_yaw = trig::limit_to(rotations.head_yaw, rotations.body_yaw, head_yaw_limit);
        gait.stable_head_yaw = rotations.head_yaw;
        gait.stable_count = 0;
        return;
    }
    if trig::wrap_degrees(rotations.head_yaw - gait.stable_head_yaw).abs() > STABLE_TURN {
        gait.stable_count = 0;
        gait.stable_head_yaw = rotations.head_yaw;
        rotations.body_yaw = trig::limit_to(rotations.body_yaw, rotations.head_yaw, head_yaw_limit);
        return;
    }
    gait.stable_count = gait.stable_count.saturating_add(1).min(LAST_STABLE_COUNT);
    if gait.stable_count > STABLE_TICKS {
        let share = f32::from(gait.stable_count - STABLE_TICKS) / f32::from(STABLE_TICKS);
        rotations.body_yaw = trig::limit_to(
            rotations.body_yaw,
            rotations.head_yaw,
            head_yaw_limit * (1.0 - share),
        );
    }
}
