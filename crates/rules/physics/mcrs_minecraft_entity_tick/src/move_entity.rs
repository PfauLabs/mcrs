use glam::DVec3;
use mcrs_voxel::BlockPos;

use crate::ClippedAxes;
use crate::MoveOutcome;
use crate::Mover;
use crate::MoverKind;
use crate::Physics;
use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::Probe;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::intersects;
use mcrs_minecraft_collision_query::resolve;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::CLIP;
use mcrs_minecraft_collision_shape::COLLISION;
use mcrs_minecraft_collision_shape::CollisionTable;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::EFFECT_OFFSET;
use mcrs_minecraft_collision_world::MOVEMENT_OFFSET;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_collision_world::QueryVariant;
use mcrs_minecraft_collision_world::ShapeContext;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::MoveFlags;

const MINOR_ANGLE: f32 = 0.139_626_34;

pub fn move_entity<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    mover: &Mover,
    body: &mut BodyState,
    kind: MoverKind,
    displacement: DVec3,
    scratch: &mut Scratch,
) -> MoveOutcome {
    let mut d = displacement;
    if mover.physics == Physics::Pass {
        body.position += d;
        body.flags.horizontal_collision = false;
        body.flags.vertical_collision = false;
        body.flags.below_collision = false;
        body.flags.minor_collision = false;
        return MoveOutcome {
            requested: d,
            resolved: d,
            step: None,
            clipped: ClippedAxes::default(),
            bounce: None,
        };
    }
    if body.stuck.length_squared() > COLLISION {
        if kind != MoverKind::Piston {
            d *= body.stuck;
        }
        body.stuck = DVec3::ZERO;
        body.velocity = DVec3::ZERO;
    }
    let bounds = Aabb::of_entity(body.position, mover.width, mover.height);
    let entity = mover.query_entity(body);
    if mover.keeps_to_edges
        && mover.shift
        && d.y <= 0.0
        && matches!(kind, MoverKind::Own | MoverKind::Player)
    {
        let edge = Edge {
            entity: &entity,
            bounds,
            on_ground: body.flags.on_ground,
            fall_distance: body.fall_distance,
            step_height: mover.step_height,
        };
        d = back_off(view, &edge, d, scratch);
    }
    let probe = Probe {
        entity,
        bounds,
        displacement: d,
        step_height: mover.step_height,
        on_ground: body.flags.on_ground,
    };
    let resolved = resolve(view, &probe, scratch);
    let r = resolved.displacement;
    let r_squared = r.length_squared();
    if r_squared > COLLISION || d.length_squared() - r_squared < COLLISION {
        body.position += r;
    }
    let clipped = ClippedAxes {
        x: (d.x - r.x).abs() >= CLIP,
        z: (d.z - r.z).abs() >= CLIP,
    };
    let vertical_changed = set_flags(&mut body.flags, mover, d, r, clipped);
    let table = &view.tables.collision;
    if vertical_changed {
        find_support(view, mover, body, r);
    }
    let bounce = if mover.side.has_authority() {
        collide_velocity(view.world, table, mover, body, d, r, clipped)
    } else {
        None
    };
    apply_speed_factor(view.world, table, mover, body);
    MoveOutcome {
        requested: d,
        resolved: r,
        step: resolved.step,
        clipped,
        bounce,
    }
}

fn find_support<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    mover: &Mover,
    body: &mut BodyState,
    r: DVec3,
) {
    if !body.flags.on_ground {
        body.support = None;
        body.support_missed = false;
        return;
    }
    let bounds = Aabb::of_entity(body.position, mover.width, mover.height);
    let entity = mover.query_entity(body);
    let context = ShapeContext {
        entity: &entity,
        feet: body.position.y,
        variant: QueryVariant::Collision,
    };
    let found = mcrs_minecraft_collision_world::find_support(
        view.world,
        &view.tables.collision,
        &context,
        &bounds,
        r,
        body.support_missed,
    );
    body.support = found.block;
    body.support_missed = found.missed;
}

fn set_flags(
    flags: &mut MoveFlags,
    mover: &Mover,
    d: DVec3,
    r: DVec3,
    clipped: ClippedAxes,
) -> bool {
    flags.horizontal_collision = clipped.x || clipped.z;
    let vertical_changed = d.y != 0.0 || mover.side.has_authority();
    if vertical_changed {
        flags.vertical_collision = r.y != d.y;
        flags.below_collision = flags.vertical_collision && d.y < 0.0;
        flags.on_ground = flags.below_collision;
    }
    flags.minor_collision = flags.horizontal_collision
        && mover
            .intent
            .is_some_and(|intent| is_minor(intent, DVec3::new(r.x, 0.0, r.z)));
    vertical_changed
}

fn is_minor(intent: DVec3, moved: DVec3) -> bool {
    let intent_squared = intent.length_squared();
    let moved_squared = moved.length_squared();
    if intent_squared < CLIP || moved_squared < CLIP {
        return false;
    }
    let cosine = intent.dot(moved) / (intent_squared * moved_squared).sqrt();
    cosine.acos() < f64::from(MINOR_ANGLE)
}

fn collide_velocity<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    mover: &Mover,
    body: &mut BodyState,
    d: DVec3,
    r: DVec3,
    clipped: ClippedAxes,
) -> Option<BlockPos> {
    let flags = body.flags;
    if !((d.y != 0.0 && flags.vertical_collision) || flags.horizontal_collision) {
        return None;
    }
    let restitution = if mover.shift { 0.0 } else { mover.restitution };
    let before = body.velocity;
    let effect = entity_offset_block(world, table, body, EFFECT_OFFSET);
    let mut bounced = false;
    if clipped.x {
        body.velocity.x = -before.x * restitution;
        bounced |= restitution > 0.0;
    }
    if clipped.z {
        body.velocity.z = -before.z * restitution;
        bounced |= restitution > 0.0;
    }
    if flags.vertical_collision {
        let mut vertical = restitution;
        if flags.below_collision {
            let block = table.state(state_at(world, effect));
            vertical = if -before.y <= mover.gravity
                || mover.shift
                || block.flags.contains(BlockFlags::SUPPRESSES_BOUNCE)
            {
                0.0
            } else {
                let block_bounce = block.motion.bounce * mover.block_bounce_factor;
                vertical.max(f64::from(block_bounce))
            };
        }
        body.velocity.y = if vertical > 0.0 {
            let part = r.y / before.y;
            let drag = f64::from(mover.vertical_drag);
            (part * mover.gravity - before.y) * (1.0 + part * (drag - 1.0)) * vertical
        } else {
            (0.0 - before.y) * 1.0 * 0.0
        };
        bounced |= vertical > 0.0;
    }
    bounced.then_some(effect)
}

fn apply_speed_factor<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    mover: &Mover,
    body: &mut BodyState,
) {
    let factor = f64::from(speed_factor(world, table, body, mover.movement_efficiency));
    body.velocity.x *= factor;
    body.velocity.z *= factor;
}

pub fn speed_factor<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    body: &BodyState,
    efficiency: Option<f32>,
) -> f32 {
    let own = table.state(state_at(world, block_at(body.position)));
    let mut factor = own.motion.speed_factor;
    if !own.flags.contains(BlockFlags::OWN_SPEED_FACTOR) && factor == 1.0 {
        let below = entity_offset_block(world, table, body, MOVEMENT_OFFSET);
        factor = table.state(state_at(world, below)).motion.speed_factor;
    }
    if let Some(efficiency) = efficiency {
        factor += efficiency * (1.0 - factor);
    }
    factor
}

pub(crate) fn friction_below<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    body: &BodyState,
) -> f32 {
    let below = entity_offset_block(world, table, body, MOVEMENT_OFFSET);
    table.state(state_at(world, below)).motion.friction
}

pub fn entity_offset_block<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    body: &BodyState,
    offset: f32,
) -> BlockPos {
    let flags = body.support.map_or(BlockFlags::empty(), |at| {
        table.state(state_at(world, at)).flags
    });
    mcrs_minecraft_collision_world::offset_block(body.support, flags, body.position, offset)
}

const STEP: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge<'a> {
    entity: &'a QueryEntity,
    bounds: Aabb,
    on_ground: bool,
    fall_distance: f64,
    step_height: f32,
}

fn back_off<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    edge: &Edge<'_>,
    d: DVec3,
    scratch: &mut Scratch,
) -> DVec3 {
    let height = f64::from(edge.step_height);
    let above_ground = edge.on_ground
        || (edge.fall_distance < height
            && !can_fall(view, edge, height - edge.fall_distance, 0.0, 0.0, scratch));
    if !above_ground {
        return d;
    }
    let sign_x = d.x.signum();
    let sign_z = d.z.signum();
    let mut x = d.x;
    let mut z = d.z;
    while x != 0.0 && can_fall(view, edge, height, x, 0.0, scratch) {
        x = shorten(x, sign_x);
    }
    while z != 0.0 && can_fall(view, edge, height, 0.0, z, scratch) {
        z = shorten(z, sign_z);
    }
    while x != 0.0 && z != 0.0 && can_fall(view, edge, height, x, z, scratch) {
        x = shorten(x, sign_x);
        z = shorten(z, sign_z);
    }
    DVec3::new(x, d.y, z)
}

fn shorten(value: f64, sign: f64) -> f64 {
    if value.abs() <= STEP {
        0.0
    } else {
        value - sign * STEP
    }
}

fn can_fall<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    edge: &Edge<'_>,
    depth: f64,
    dx: f64,
    dz: f64,
    scratch: &mut Scratch,
) -> bool {
    let bounds = edge.bounds;
    let test = Aabb::new(
        DVec3::new(
            bounds.min.x + COLLISION + dx,
            bounds.min.y - depth - COLLISION,
            bounds.min.z + COLLISION + dz,
        ),
        DVec3::new(
            bounds.max.x - COLLISION + dx,
            bounds.min.y,
            bounds.max.z - COLLISION + dz,
        ),
    );
    !intersects(view, edge.entity, test, &mut scratch.entities)
}
