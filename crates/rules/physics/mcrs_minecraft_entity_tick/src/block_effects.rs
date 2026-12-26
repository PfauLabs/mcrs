use glam::DVec3;
use glam::IVec3;
use mcrs_voxel::BlockPos;

use crate::BlockAction;
use crate::MovePath;
use crate::Mover;
use crate::Side;
use crate::fluid::fluid_contact;
use crate::fluid::surface_height;
use crate::move_body::body_offset_block;
use crate::travel::FluidTravel;
use mcrs_minecraft_collision_query::BodyView;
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
use mcrs_minecraft_collision_world::ShapeContext;
use mcrs_minecraft_collision_world::any_section;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_collision_world::entity_shape;
use mcrs_minecraft_collision_world::floor_block;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::FluidContact;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::MoveFlags;
use mcrs_minecraft_motion_state::StuckIgnore;
use mcrs_minecraft_motion_state::fluid_jump_threshold;
use mcrs_minecraft_pose::Dimensions;

const WATER_DRAG: f32 = 0.8;
const WHOLE_PART: f64 = 0.999_990_000_000_252_6;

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

pub fn apply<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    context: &EffectContext<'_>,
    body: &mut BodyState,
    gait: Option<&mut GaitState>,
    actions: &mut Vec<BlockAction>,
) {
    let table = &view.tables.collision;
    let mover = context.mover;
    if body.flags.on_ground {
        let at = body_offset_block(view.world, table, body, EFFECT_OFFSET);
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Toucher {
    pub key: EntityUuid,
    pub dimensions: Dimensions,
    pub path: MovePath,
    pub on_ground: bool,
}

pub fn touch_blocks<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    toucher: &Toucher,
    actions: &mut Vec<BlockAction>,
) -> FluidContact {
    let Toucher {
        key,
        dimensions,
        path,
        on_ground,
    } = *toucher;
    let mover = Mover {
        fluid: Some(FluidTravel {
            water_drag: WATER_DRAG,
            jump_threshold: fluid_jump_threshold(dimensions.eye_height),
        }),
        ..Mover::new(key, dimensions, Side::Server { authority: true })
    };
    let mut body = BodyState {
        position: path.end,
        flags: MoveFlags {
            on_ground,
            ..MoveFlags::default()
        },
        fluid: fluid_contact(view, path.end, dimensions),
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
    apply(view, &context, &mut body, None, actions);
    body.fluid
}

fn inside_blocks<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    context: &EffectContext<'_>,
    body: &mut BodyState,
    actions: &mut Vec<BlockAction>,
) -> bool {
    let table = &view.tables.collision;
    let mover = context.mover;
    let from = Aabb::of_body(context.path.start, mover.width, mover.height).deflate(CLIP);
    let to = Aabb::of_body(context.path.end, mover.width, mover.height).deflate(CLIP);
    let delta = to.min - from.min;
    let low = from.min.min(to.min);
    let high = from.max.max(to.max);
    let mut touched_powder_snow = false;
    let [x0, y0, z0] = low.to_array().map(floor_block);
    let [x1, y1, z1] = high.to_array().map(floor_block);
    if !any_section(view.world, [x0, y0, z0], [x1, y1, z1], |masks| {
        masks.inside || context.mover.fluid.is_some() && masks.fluid
    }) {
        return false;
    }
    for z in z0..=z1 {
        for y in y0..=y1 {
            for x in x0..=x1 {
                let at = BlockPos::new(x, y, z);
                let block = table.state(state_at(view.world, at));
                let fluid =
                    context.mover.fluid.is_some() && block.flags.contains(BlockFlags::FLUID);
                if !fluid && !block.acts_inside() {
                    continue;
                }
                let cell = Aabb::new(at.as_dvec3(), at.as_dvec3() + DVec3::ONE);
                let Some(part) = sweep_part(&from, delta, &cell) else {
                    continue;
                };
                if fluid {
                    path_contact(view, &from, delta, part, &block, at, body);
                }
                if !block.acts_inside() {
                    continue;
                }
                let shape = inside_boxes(view, context, body, block, at);
                if context.updates_fall
                    && block.flags.contains(BlockFlags::FALL_DAMAGE_RESETTING)
                    && feet_reset_fall(context, delta, part, shape, at)
                {
                    body.fall_distance = 0.0;
                }
                if let Some(boxes) = shape
                    && !centre_touches(&from, delta, part, boxes, at)
                {
                    continue;
                }
                if block.flags.contains(BlockFlags::INSIDE_ACTION) {
                    actions.push(BlockAction::Inside(at));
                }
                if block.inside == InsideEffect::PowderSnow {
                    touched_powder_snow = true;
                }
                inside_effect(view, context, body, block.inside, at);
            }
        }
    }
    touched_powder_snow
}

fn path_contact<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    from: &Aabb,
    delta: DVec3,
    part: Part,
    cell: &StateCollision,
    at: BlockPos,
    body: &mut BodyState,
) {
    let top = DVec3::new(1.0, surface_height(view, cell, at), 1.0);
    if !centre_touches(from, delta, part, &[Aabb::new(DVec3::ZERO, top)], at) {
        return;
    }
    if cell.flags.contains(BlockFlags::WATER) {
        body.fluid.path_water = true;
    } else {
        body.fluid.path_lava = true;
    }
}

fn inside_boxes<'t, W: CollisionWorld, B: BodyView>(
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

fn inside_effect<W: CollisionWorld, B: BodyView>(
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

fn bubble_column<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    context: &EffectContext<'_>,
    body: &mut BodyState,
    effect: InsideEffect,
    at: BlockPos,
) {
    let MovePath { start, end } = context.path;
    let bounds = Aabb::of_body(end, context.mover.width, context.mover.height).deflate(CLIP);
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

fn fall_distance<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    context: &EffectContext<'_>,
    body: &mut BodyState,
    actions: &mut Vec<BlockAction>,
) {
    if context.dy < 0.0 {
        body.fall_distance -= context.dy;
    }
    if context.mover.fluid.is_some() {
        body.fall_distance *= fall_multiplier(&body.fluid);
    }
    if body.flags.on_ground {
        if body.fall_distance > 0.0 {
            let at = body_offset_block(view.world, &view.tables.collision, body, EFFECT_OFFSET);
            actions.push(BlockAction::Fall {
                at,
                distance: body.fall_distance,
            });
        }
        body.fall_distance = 0.0;
    }
}

fn fall_multiplier(fluid: &FluidContact) -> f64 {
    if fluid.path_water || fluid.in_water() {
        0.0
    } else if fluid.in_lava() {
        0.5
    } else {
        1.0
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
