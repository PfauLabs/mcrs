use core::ops::ControlFlow;
use glam::BVec3;
use glam::DVec3;
use glam::IVec3;
use mcrs_voxel::BlockPos;

use crate::BlockAction;
use crate::MovePath;
use crate::Mover;
use crate::Side;
use crate::fluid::surface_height;
use crate::move_entity::entity_offset_block;
use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::CLIP;
use mcrs_minecraft_collision_shape::COLLISION;
use mcrs_minecraft_collision_shape::InsideEffect;
use mcrs_minecraft_collision_shape::InsideShape;
use mcrs_minecraft_collision_shape::ShapeClass;
use mcrs_minecraft_collision_shape::StateCollision;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::EFFECT_OFFSET;
use mcrs_minecraft_collision_world::QueryVariant;
use mcrs_minecraft_collision_world::SectionMasks;
use mcrs_minecraft_collision_world::ShapeContext;
use mcrs_minecraft_collision_world::any_section;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_collision_world::entity_shape;
use mcrs_minecraft_collision_world::floor_block;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_row::StuckIgnore;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::FluidContact;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_pose::Dimensions;

const WHOLE_PART: f64 = 0.999_990_000_000_252_6;
const SEGMENT_STEPS: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectContext<'a> {
    pub mover: &'a Mover,
    pub stuck_ignore: StuckIgnore,
    pub powder_snow_needs_inside: bool,
    pub path: MovePath,
    pub dy: f64,
    pub flying: bool,
    pub updates_fall: bool,
    pub weaving: bool,
}

pub fn apply<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    context: &EffectContext<'_>,
    body: &mut BodyState,
    gait: Option<&mut GaitState>,
    actions: &mut Vec<BlockAction>,
) {
    let table = &view.tables.collision;
    let mover = context.mover;
    if body.flags.on_ground {
        let at = entity_offset_block(view.world, table, body, EFFECT_OFFSET);
        let block = table.state(state_at(view.world, at));
        if block.flags.contains(BlockFlags::STEP_ACTION) {
            actions.push(BlockAction::Step(at));
        }
        let vertical = body.velocity.y.abs();
        if block.flags.contains(BlockFlags::SLIME) && vertical < 0.1 && !mover.shift {
            let factor = 0.4 + vertical * 0.2;
            body.velocity.x *= factor;
            body.velocity.z *= factor;
        }
    }
    let touched_powder_snow = inside_blocks(view, context, body, actions);
    if let Some(gait) = gait {
        gait.in_powder_snow = touched_powder_snow;
    }
    if context.updates_fall {
        fall_distance(view, context, body, actions);
    }
}

pub fn touch_blocks<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    key: EntityUuid,
    dimensions: Dimensions,
    path: MovePath,
    actions: &mut Vec<BlockAction>,
) {
    let mover = Mover::new(key, dimensions, Side::Server { authority: true });
    let mut body = BodyState {
        position: path.end,
        ..BodyState::default()
    };
    let context = EffectContext {
        mover: &mover,
        stuck_ignore: StuckIgnore::None,
        powder_snow_needs_inside: false,
        path,
        dy: 0.0,
        flying: false,
        updates_fall: false,
        weaving: false,
    };
    inside_blocks(view, &context, &mut body, actions);
}

fn inside_blocks<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    context: &EffectContext<'_>,
    body: &mut BodyState,
    actions: &mut Vec<BlockAction>,
) -> bool {
    let mover = context.mover;
    let fluids = mover.fluid.is_some();
    let mut touched_powder_snow = false;
    let _ = sweep_cells(
        view,
        context.path,
        mover.width,
        mover.height,
        |masks| masks.inside || fluids && masks.fluid,
        |block| {
            fluids
                && block
                    .flags
                    .intersects(BlockFlags::FLUID | BlockFlags::WATER)
                || block.acts_inside()
        },
        |sweep, block, at, part| {
            if fluids
                && block
                    .flags
                    .intersects(BlockFlags::FLUID | BlockFlags::WATER)
                && fluid_touches(view, sweep, part, &block, at)
            {
                if block.flags.contains(BlockFlags::WATER) {
                    body.fluid.path_water = true;
                } else {
                    body.fluid.path_lava = true;
                }
            }
            if !block.acts_inside() {
                return ControlFlow::Continue(());
            }
            let shape = inside_boxes(view, context, body, block, at);
            if context.updates_fall
                && block.flags.contains(BlockFlags::FALL_DAMAGE_RESETTING)
                && feet_reset_fall(context, sweep.delta, part, shape, at)
            {
                body.fall_distance = 0.0;
            }
            if let Some(boxes) = shape
                && !centre_touches(&sweep.from, sweep.delta, part, boxes, at)
            {
                return ControlFlow::Continue(());
            }
            if block.flags.contains(BlockFlags::INSIDE_ACTION) {
                actions.push(BlockAction::Inside(at));
            }
            if block.inside == InsideEffect::PowderSnow {
                touched_powder_snow = true;
            }
            inside_effect(view, context, body, block.inside, at);
            ControlFlow::Continue(())
        },
    );
    touched_powder_snow
}

#[derive(Clone, Copy, Debug)]
struct Sweep {
    from: Aabb,
    delta: DVec3,
}

fn sweep_cells<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    path: MovePath,
    width: f32,
    height: f32,
    section: impl Fn(&SectionMasks) -> bool,
    wanted: impl Fn(&StateCollision) -> bool,
    mut visit: impl FnMut(&Sweep, StateCollision, BlockPos, Part) -> ControlFlow<()>,
) -> ControlFlow<()> {
    let from = Aabb::of_entity(path.start, width, height).deflate(CLIP);
    let to = Aabb::of_entity(path.end, width, height).deflate(CLIP);
    let sweep = Sweep {
        from,
        delta: to.min - from.min,
    };
    let limit = walk_limit(&from, sweep.delta);
    let truncated = limit < 1.0;
    let reached = if truncated {
        from.translate(sweep.delta * limit)
    } else {
        to
    };
    let [low, high] = cell_span(from.min.min(reached.min), from.max.max(reached.max));
    let [end_low, end_high] = cell_span(to.min, to.max);
    if !any_section(view.world, low, high, &section)
        && !(truncated && any_section(view.world, end_low, end_high, &section))
    {
        return ControlFlow::Continue(());
    }
    let walked = move |at: &[i32; 3]| {
        let at = IVec3::from_array(*at);
        at.cmpge(IVec3::from_array(low)).all() && at.cmple(IVec3::from_array(high)).all()
    };
    let rest = truncated
        .then(|| cells_in(end_low, end_high).filter(move |at| !walked(at)))
        .into_iter()
        .flatten();
    for [x, y, z] in cells_in(low, high).chain(rest) {
        let at = BlockPos::new(x, y, z);
        let block = view.tables.collision.state(state_at(view.world, at));
        if !wanted(&block) {
            continue;
        }
        let cell = Aabb::new(at.as_dvec3(), at.as_dvec3() + DVec3::ONE);
        if let Some(part) = sweep_part(&sweep.from, sweep.delta, &cell)
            && (part.start < limit || to.intersects(&cell))
        {
            visit(&sweep, block, at, part)?;
        }
    }
    ControlFlow::Continue(())
}

fn walk_limit(from: &Aabb, delta: DVec3) -> f64 {
    let forward = delta.cmpgt(DVec3::ZERO);
    let corner = DVec3::select(forward, from.max, from.min);
    let ahead = DVec3::select(
        forward,
        corner.floor() + DVec3::ONE - corner,
        corner - corner.floor(),
    );
    let step = delta.abs().recip();
    let mut next = DVec3::select(delta.cmpeq(DVec3::ZERO), DVec3::INFINITY, ahead * step);
    let mut limit = 0.0;
    for _ in 0..SEGMENT_STEPS {
        let axis = next.min_position();
        limit = next.min_element();
        let crossed = BVec3::new(axis == 0, axis == 1, axis == 2);
        next += DVec3::select(crossed, step, DVec3::ZERO);
    }
    limit
}

fn cell_span(low: DVec3, high: DVec3) -> [[i32; 3]; 2] {
    [low, high].map(|corner| corner.to_array().map(floor_block))
}

fn cells_in(low: [i32; 3], high: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    (low[2]..=high[2]).flat_map(move |z| {
        (low[1]..=high[1]).flat_map(move |y| (low[0]..=high[0]).map(move |x| [x, y, z]))
    })
}

fn fluid_touches<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    sweep: &Sweep,
    part: Part,
    cell: &StateCollision,
    at: BlockPos,
) -> bool {
    let top = DVec3::new(1.0, surface_height(view, cell, at), 1.0);
    let fluid = [Aabb::new(DVec3::ZERO, top)];
    centre_touches(&sweep.from, sweep.delta, part, &fluid, at)
}

#[must_use]
pub fn fluids_on_path<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    path: MovePath,
    dimensions: Dimensions,
) -> FluidContact {
    let mut contact = FluidContact::default();
    let _ = sweep_cells(
        view,
        path,
        dimensions.width,
        dimensions.height,
        |masks| masks.fluid,
        |block| {
            block
                .flags
                .intersects(BlockFlags::FLUID | BlockFlags::WATER)
        },
        |sweep, block, at, part| {
            if fluid_touches(view, sweep, part, &block, at) {
                if block.flags.contains(BlockFlags::WATER) {
                    contact.path_water = true;
                } else {
                    contact.path_lava = true;
                }
            }
            if contact.path_water && contact.path_lava {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        },
    );
    contact
}

fn inside_boxes<'t, W: CollisionWorld, B: EntityColliders>(
    view: View<'t, W, B>,
    context: &EffectContext<'_>,
    body: &BodyState,
    block: StateCollision,
    at: BlockPos,
) -> Option<&'t [Aabb]> {
    let table = &view.tables.collision;
    match block.inside_shape {
        InsideShape::FullCube => None,
        InsideShape::Boxes(range) => Some(table.inside_boxes(range)),
        InsideShape::Collision => {
            let entity = context.mover.query_entity(body);
            let shape_context = ShapeContext {
                entity: &entity,
                feet: body.position.y,
                variant: QueryVariant::Collision,
            };
            let deep = entity_shape(table, block, at, &shape_context)
                .is_some_and(|shape| shape == table.powder_snow_deep());
            deep.then(|| table.inside_boxes(table.powder_snow_deep_inside()))
        }
    }
}

fn feet_reset_fall(
    context: &EffectContext<'_>,
    delta: DVec3,
    part: Part,
    shape: Option<&[Aabb]>,
    at: BlockPos,
) -> bool {
    let length = part.end - part.start;
    if delta.length_squared() * length * length < COLLISION {
        return false;
    }
    let from = context.path.start + delta * part.start;
    let feet = Aabb::new(from, from);
    let cell = [Aabb::new(DVec3::ZERO, DVec3::ONE)];
    shape
        .unwrap_or(&cell)
        .iter()
        .any(|bounds| sweep_part(&feet, delta * length, &bounds.translate(at.as_dvec3())).is_some())
}

fn centre_touches(from: &Aabb, delta: DVec3, part: Part, boxes: &[Aabb], at: BlockPos) -> bool {
    let half = from.size() / 2.0 - DVec3::splat(COLLISION);
    let start = (from.min + from.max) / 2.0 + delta * part.start;
    let centre = Aabb::new(start, start);
    let along = delta * (part.end - part.start);
    boxes.iter().any(|bounds| {
        let grown = bounds.translate(at.as_dvec3()).inflate(half);
        sweep_part(&centre, along, &grown).is_some()
    })
}

fn inside_effect<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    context: &EffectContext<'_>,
    body: &mut BodyState,
    effect: InsideEffect,
    at: BlockPos,
) {
    let multiplier = match effect {
        InsideEffect::None => return,
        InsideEffect::Honey => {
            slide(context.mover, body, at);
            return;
        }
        InsideEffect::BubblesUp | InsideEffect::BubblesDown => {
            if context.mover.fluid.is_some() {
                bubble_column(view, context, body, effect, at);
            }
            return;
        }
        InsideEffect::Cobweb if context.weaving => DVec3::new(0.5, 0.25, 0.5),
        InsideEffect::Cobweb => DVec3::new(0.25, f64::from(0.05_f32), 0.25),
        InsideEffect::SweetBerryBush => DVec3::new(f64::from(0.8_f32), 0.75, f64::from(0.8_f32)),
        InsideEffect::PowderSnow => {
            if context.powder_snow_needs_inside {
                let floor = block_at(body.position);
                let class = view
                    .tables
                    .collision
                    .state(state_at(view.world, floor))
                    .class;
                if class != ShapeClass::PowderSnow {
                    return;
                }
            }
            DVec3::new(f64::from(0.9_f32), 1.5, f64::from(0.9_f32))
        }
    };
    if context.flying || context.stuck_ignore.ignores(effect) {
        return;
    }
    body.stuck = multiplier;
    body.fall_distance = 0.0;
}

fn bubble_column<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    context: &EffectContext<'_>,
    body: &mut BodyState,
    effect: InsideEffect,
    at: BlockPos,
) {
    let MovePath { start, end } = context.path;
    let bounds = Aabb::of_entity(end, context.mover.width, context.mover.height).deflate(CLIP);
    let cell = Aabb::new(at.as_dvec3(), at.as_dvec3() + DVec3::ONE);
    if !bounds.intersects(&cell) && (end - start).length() <= WHOLE_PART {
        return;
    }
    let above = view
        .tables
        .collision
        .state(state_at(view.world, at + IVec3::Y));
    let is_top = above.class == ShapeClass::Empty && !above.flags.contains(BlockFlags::FLUID);
    let vertical = body.velocity.y;
    body.velocity.y = match (effect, is_top) {
        (InsideEffect::BubblesDown, false) => (vertical - 0.03).max(-0.3),
        (InsideEffect::BubblesDown, true) => (vertical - 0.03).max(-0.9),
        (_, false) => (vertical + 0.06).min(0.7),
        (_, true) => (vertical + 0.1).min(1.8),
    };
    if !is_top {
        body.fall_distance = 0.0;
    }
}

fn slide(mover: &Mover, body: &mut BodyState, at: BlockPos) {
    let position = body.position;
    let velocity = body.velocity;
    let drag = f64::from(0.98_f32);
    let falling = velocity.y / drag + 0.08;
    let half_width = f64::from(mover.width / 2.0);
    let reach = 0.4375 + half_width;
    let beside = (f64::from(at.x) + 0.5 - position.x).abs() + COLLISION > reach
        || (f64::from(at.z) + 0.5 - position.z).abs() + COLLISION > reach;
    if body.flags.on_ground
        || position.y > f64::from(at.y) + 0.9375 - COLLISION
        || falling >= -0.08
        || !beside
    {
        return;
    }
    if falling < -0.13 {
        let factor = -0.05 / falling;
        body.velocity.x *= factor;
        body.velocity.z *= factor;
    }
    body.velocity.y = (-0.05 - 0.08) * drag;
    body.fall_distance = 0.0;
}

fn fall_distance<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    context: &EffectContext<'_>,
    body: &mut BodyState,
    actions: &mut Vec<BlockAction>,
) {
    if context.dy < 0.0 {
        body.fall_distance -= context.dy;
    }
    if context.mover.fluid.is_some() {
        body.fall_distance *= body.fluid.fall_multiplier();
    }
    if body.flags.on_ground {
        if body.fall_distance > 0.0 {
            let at = entity_offset_block(view.world, &view.tables.collision, body, EFFECT_OFFSET);
            actions.push(BlockAction::Fall {
                at,
                distance: body.fall_distance,
            });
        }
        body.fall_distance = 0.0;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    start: f64,
    end: f64,
}

fn sweep_part(from: &Aabb, delta: DVec3, cell: &Aabb) -> Option<Part> {
    let mut low = f64::NEG_INFINITY;
    let mut high = f64::INFINITY;
    for ((start_min, start_max), (cell_min, cell_max), step) in [
        ((from.min.x, from.max.x), (cell.min.x, cell.max.x), delta.x),
        ((from.min.y, from.max.y), (cell.min.y, cell.max.y), delta.y),
        ((from.min.z, from.max.z), (cell.min.z, cell.max.z), delta.z),
    ] {
        if step == 0.0 {
            if start_min >= cell_max || start_max <= cell_min {
                return None;
            }
            continue;
        }
        let enter = (cell_min - start_max) / step;
        let leave = (cell_max - start_min) / step;
        low = low.max(enter.min(leave));
        high = high.min(enter.max(leave));
    }
    (low < high && low < 1.0 && high > 0.0).then(|| Part {
        start: low.max(0.0),
        end: high.min(1.0),
    })
}
