use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_trig as trig;
use mcrs_minecraft_trig::Sine;

use crate::BlockAction;
use crate::EntityState;
use crate::MovePath;
use crate::Mover;
use crate::MoverKind;
use crate::Physics;
use crate::Rest;
use crate::Side;
use crate::block_effects;
use crate::block_effects::EffectContext;
use crate::fluid;
use crate::move_body::body_offset_block;
use crate::move_body::friction_below;
use crate::move_body::move_body;
use crate::open_air;
use crate::rest::same_bits;
use crate::travel;
use crate::travel::TravelInput;
use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::intersects;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::CLIP;
use mcrs_minecraft_collision_shape::COLLISION;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::MOVEMENT_OFFSET;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_motion_state::Body;
use mcrs_minecraft_motion_state::Category;
use mcrs_minecraft_motion_state::Living;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_motion_state::Travel;

const DRAG: f32 = 0.98;
const GROUND_BOUNCE: DVec3 = DVec3::new(0.7, -0.5, 0.7);
const SMALL_SPEED: f64 = 0.003;
const JUMP_DELAY: u8 = 10;
const AIR_SPEED: f32 = 0.02;
const ITEM_STOP: f64 = 1.0e-6;

pub fn tick_entity<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    side: Side,
    row: &MotionRow,
    entity: &mut EntityState,
    wake: bool,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> TickOutcome {
    let cycle = row.category != Category::Item || item_moves(entity);
    if wake {
        entity.rest = Rest::Awake;
    }
    if cycle && let Rest::Resting(state) = entity.rest {
        entity.body = state;
        return TickOutcome::default();
    }
    let before = entity.body;
    let first_action = actions.len();
    let outcome = match row.category {
        Category::Walker | Category::Omnidirectional => {
            tick_living(view, side, row, entity, actions, scratch)
        }
        Category::Item | Category::FallingBlock | Category::PrimedTnt | Category::ExperienceOrb => {
            tick_other(view, side, row, entity, actions, scratch)
        }
    };
    if cycle {
        let quiet = actions.len() == first_action
            && entity.body.stuck == DVec3::ZERO
            && !entity.body.in_water
            && !entity.body.in_lava
            && entity.living.is_none_or(|living| is_idle(&living));
        let reference = match (row.category, entity.rest) {
            (Category::Item, Rest::Candidate(state) | Rest::Resting(state)) => Some(state),
            (Category::Item, Rest::Awake) => None,
            _ => Some(before),
        };
        let fixed_point = quiet && reference.is_some_and(|state| same_bits(&state, &entity.body));
        entity.rest = if fixed_point {
            Rest::Resting(entity.body)
        } else if row.category == Category::Item {
            Rest::Candidate(entity.body)
        } else {
            Rest::Awake
        };
    }
    outcome
}

fn is_idle(living: &Living) -> bool {
    living.input.length_squared() < 1.0e-7
        && !living.jump
        && living.jump_delay == 0
        && living
            .steering
            .is_none_or(|steering| steering.input.length_squared() < 1.0e-7 && !steering.jump)
}

fn tick_living<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    side: Side,
    row: &MotionRow,
    entity: &mut EntityState,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> TickOutcome {
    let Some(mut living) = entity.living else {
        return TickOutcome::default();
    };
    let attributes = living.attributes;
    let dimensions = row.dimensions.scaled(attributes.scale as f32);
    let body = &mut entity.body;
    fluid::update_fluid_contact(view, dimensions, body, true, false, false);
    living.jump_delay = living.jump_delay.saturating_sub(1);
    for component in [
        &mut body.velocity.x,
        &mut body.velocity.y,
        &mut body.velocity.z,
    ] {
        if component.abs() < SMALL_SPEED {
            *component = 0.0;
        }
    }
    living.input.sideways *= DRAG;
    living.input.forward *= DRAG;
    if let Some(steering) = living.steering {
        living.input = steering.input;
        living.jump = steering.jump;
        living.speed = steering.speed;
    }
    let omnidirectional = row.category == Category::Omnidirectional;
    let air_drag = attributes.air_drag_modifier as f32;
    let vertical_drag = if omnidirectional {
        travel::modifier(0.91, air_drag)
    } else {
        travel::modifier(DRAG, air_drag)
    };
    let mut mover = living_mover(entity.key, side, row, &living, vertical_drag, dimensions);
    let fluid_threshold = fluid::fluid_jump_threshold(dimensions.eye_height);
    if !living.jump {
        living.jump_delay = 0;
    } else if (body.in_water && (!body.flags.on_ground || body.water_height > fluid_threshold))
        || (body.in_lava && (!body.flags.on_ground || body.lava_height > fluid_threshold))
    {
        body.velocity.y += fluid::FLUID_JUMP_IMPULSE;
    } else if body.flags.on_ground && living.jump_delay == 0 {
        let attributes = &living.attributes;
        jump(
            view,
            body,
            attributes.jump_strength,
            living.effects.jump_boost,
            None,
        );
        living.jump_delay = JUMP_DELAY;
    }
    let effects = living.effects;
    if effects.slow_falling || effects.levitation.is_some() {
        body.fall_distance = 0.0;
    }
    let start = body.position;
    let mut dy = 0.0;
    if living.travel == Travel::Open {
        mover.gravity = if entity.no_gravity {
            0.0
        } else {
            attributes.gravity
        };
        let input = TravelInput {
            mover: &mover,
            attributes: &attributes,
            effects: &effects,
            input: living.input,
            speed: living.speed,
            air_speed: AIR_SPEED,
            yaw: living.orientation.yaw,
            jump: living.jump,
            omnidirectional,
            climbs_powder_snow: living.in_powder_snow && living.walks_on_powder_snow,
            player: false,
            flying: false,
            sprinting: false,
            eye_height: dimensions.eye_height,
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
        weaving: living.effects.weaving,
    };
    block_effects::apply(view, &context, body, Some(&mut living), actions);
    fluid::apply_bubble_columns(view, dimensions, body, false);
    entity.living = Some(living);
    TickOutcome::default()
}

fn living_mover(
    key: EntityUuid,
    side: Side,
    row: &MotionRow,
    living: &Living,
    vertical_drag: f32,
    dimensions: Dimensions,
) -> Mover {
    let attributes = &living.attributes;
    Mover {
        step_height: attributes.step_height as f32,
        restitution: attributes.bounciness,
        block_bounce_factor: row.block_bounce_factor,
        vertical_drag,
        movement_efficiency: Some(attributes.movement_efficiency as f32),
        powder_snow_solid: row.powder_snow_solid,
        walks_on_powder_snow: living.walks_on_powder_snow,
        ..Mover::new(key, dimensions, side)
    }
}

pub fn jump<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    body: &mut Body,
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
        let below = body_offset_block(view.world, table, body, MOVEMENT_OFFSET);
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

fn tick_other<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    side: Side,
    row: &MotionRow,
    entity: &mut EntityState,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> TickOutcome {
    if side.has_authority() && open_air::in_open_air(view, row, entity, &mut scratch.entities) {
        open_air::air_step(row, entity);
        return TickOutcome::default();
    }
    let gravity = if entity.no_gravity { 0.0 } else { row.gravity };
    let mut mover = Mover {
        block_bounce_factor: row.block_bounce_factor,
        gravity,
        powder_snow_solid: row.powder_snow_solid,
        ..Mover::new(entity.key, row.dimensions, side)
    };
    let mut outcome = TickOutcome::default();
    let moves = item_moves(entity);
    let body = &mut entity.body;
    fluid::update_fluid_contact(view, row.dimensions, body, true, false, false);
    let start = body.position;
    let category = row.category;
    let floating_item = category == Category::Item && body.in_water && body.water_height > 0.1;
    let resting_item = category == Category::Item
        && !floating_item
        && body.flags.on_ground
        && body.velocity.x * body.velocity.x + body.velocity.z * body.velocity.z <= CLIP
        && !moves;
    let falls = if floating_item {
        body.velocity.x *= f64::from(0.99_f32);
        body.velocity.z *= f64::from(0.99_f32);
        if body.velocity.y < 0.06 {
            body.velocity.y += 5.0e-4;
        }
        false
    } else {
        match category {
            Category::ExperienceOrb => {
                let bounds = Aabb::of_body(body.position, mover.width, mover.height);
                !intersects(
                    view,
                    &mover.query_entity(body),
                    bounds,
                    &mut scratch.entities,
                )
            }
            _ => true,
        }
    };
    if falls {
        body.velocity.y -= gravity;
    }
    let fall_velocity = body.velocity.y;
    let mut dy = 0.0;
    if !resting_item {
        if category == Category::Item && side.applies_corrections() {
            let bounds = Aabb::of_body(body.position, mover.width, mover.height).deflate(COLLISION);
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
        let velocity = body.velocity;
        let moved = move_body(view, &mover, body, MoverKind::Own, velocity, scratch);
        dy = applied_dy(&moved.resolved, start, body.position);
        outcome.bounced = moved.bounce.is_some();
        entity.last_path = MovePath {
            start,
            end: body.position,
        };
    }
    let context = EffectContext {
        mover: &mover,
        stuck_ignore: row.stuck_ignore,
        powder_snow_needs_inside: row.powder_snow_needs_inside,
        path: entity.last_path,
        dy,
        flying: false,
        updates_fall: true,
        weaving: false,
    };
    block_effects::apply(view, &context, body, None, actions);
    fluid::apply_bubble_columns(view, row.dimensions, body, false);
    if resting_item {
        return outcome;
    }
    if category == Category::FallingBlock && body.flags.on_ground && side.applies_corrections() {
        body.velocity *= GROUND_BOUNCE;
        outcome.landed = true;
    }
    drag_and_ground_rule(view, category, body, fall_velocity, gravity);
    if category == Category::Item
        && body.flags.on_ground
        && matches!(side, Side::Server { .. } | Side::Viewer)
    {
        for component in [&mut body.velocity.x, &mut body.velocity.z] {
            if component.abs() <= ITEM_STOP {
                *component = 0.0;
            }
        }
    }
    outcome
}

fn drag_and_ground_rule<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    category: Category,
    body: &mut Body,
    fall_velocity: f64,
    gravity: f64,
) {
    let drag = f64::from(DRAG);
    let ground = if body.flags.on_ground {
        f64::from(DRAG * friction_below(view.world, &view.tables.collision, body))
    } else {
        drag
    };
    match category {
        Category::Item => {
            body.velocity *= DVec3::new(ground, drag, ground);
            if body.flags.on_ground && body.velocity.y < 0.0 {
                body.velocity.y *= -0.5;
            }
        }
        Category::ExperienceOrb => {
            body.velocity *= ground;
            if body.flags.below_collision && fall_velocity < -gravity {
                body.velocity.y = -0.4 * fall_velocity;
            }
        }
        Category::PrimedTnt => {
            body.velocity *= drag;
            if body.flags.on_ground {
                body.velocity *= GROUND_BOUNCE;
            }
        }
        Category::FallingBlock => body.velocity *= drag,
        Category::Walker | Category::Omnidirectional => {}
    }
}

fn item_moves(entity: &EntityState) -> bool {
    entity
        .age
        .wrapping_add(u32::from(entity.phase))
        .is_multiple_of(4)
}

pub fn applied_dy(resolved: &DVec3, start: DVec3, end: DVec3) -> f64 {
    if start == end { 0.0 } else { resolved.y }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TickOutcome {
    pub landed: bool,
    pub stuck_in_block: bool,
    pub bounced: bool,
}
