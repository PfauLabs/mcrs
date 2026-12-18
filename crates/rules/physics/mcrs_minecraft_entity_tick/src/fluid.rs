use glam::DVec3;
use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::intersects;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BubbleColumnKind;
use mcrs_minecraft_collision_shape::CLIP;
use mcrs_minecraft_collision_shape::COLLISION;
use mcrs_minecraft_collision_shape::CollisionTable;
use mcrs_minecraft_collision_shape::FluidKind;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::FluidSample;
use mcrs_minecraft_collision_world::any_section;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_collision_world::floor_block;
use mcrs_minecraft_collision_world::fluid_at;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_motion_state::Body;
use mcrs_minecraft_pose::Dimensions;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

use crate::Mover;

pub const WATER_FLOW_SCALE: f64 = 0.014;
pub const LAVA_FLOW_SCALE_OVERWORLD: f64 = 0.007 / 3.0;
pub const LAVA_FLOW_SCALE_NETHER: f64 = 0.007;
pub const FLUID_JUMP_IMPULSE: f64 = 0.039_999_999_105_930_33;
pub const SHORE_STEP_OUT_Y: f64 = 0.3;
pub const WATER_DRAG_BASE: f32 = 0.8;
pub const WATER_DRAG_SPRINT: f32 = 0.9;
pub const WATER_DRAG_DOLPHINS_GRACE: f32 = 0.96;
pub const WATER_BASE_SPEED: f32 = 0.02;
pub const LAND_WATER_DRAG_TARGET: f32 = 0.546_000_06;
pub const LAVA_DRAG: f64 = 0.5;
pub const BUBBLE_UP_ACCEL: f64 = 0.06;
pub const BUBBLE_UP_CAP: f64 = 0.7;
pub const BUBBLE_SURFACE_UP_ACCEL: f64 = 0.1;
pub const BUBBLE_SURFACE_UP_CAP: f64 = 1.8;
pub const BUBBLE_DOWN_ACCEL: f64 = 0.03;
pub const BUBBLE_DOWN_CAP: f64 = -0.3;
pub const BUBBLE_SURFACE_DOWN_CAP: f64 = -0.9;

const FLUID_BOX_INSET: f64 = 0.001;
const MIN_PUSH_SPEED: f64 = 0.0045;
const SMALL_HORIZONTAL: f64 = 0.003;
const FALLING_FLOW_DOWN: f64 = -6.0;
const NEIGHBORS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FluidContact {
    pub in_water: bool,
    pub in_lava: bool,
    pub eyes_in_water: bool,
    pub eyes_in_lava: bool,
    pub water_height: f64,
    pub lava_height: f64,
    pub water_push: DVec3,
    pub water_cells: u32,
    pub lava_push: DVec3,
    pub lava_cells: u32,
}

#[must_use]
pub fn fluid_jump_threshold(eye_height: f32) -> f64 {
    if f64::from(eye_height) < 0.4 {
        0.0
    } else {
        0.4
    }
}

#[must_use]
pub fn is_point_in_fluid<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    point: DVec3,
    kind: FluidKind,
) -> bool {
    let cell = block_at(point);
    fluid_at(world, table, cell).is_some_and(|sample| {
        sample.kind == kind && point.y < f64::from(cell.y) + f64::from(sample.surface_height)
    })
}

#[must_use]
pub fn is_water_at<W: CollisionWorld>(world: &W, table: &CollisionTable, pos: BlockPos) -> bool {
    fluid_at(world, table, pos).is_some_and(|sample| sample.kind == FluidKind::Water)
}

#[must_use]
pub fn cell_flow<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    pos: BlockPos,
    sample: FluidSample,
) -> DVec3 {
    let mut flow_x = 0.0_f64;
    let mut flow_z = 0.0_f64;
    let own_level = i32::from(sample.level);
    for (dx, dz) in NEIGHBORS {
        let neighbor_pos = BlockPos::new(pos.x.saturating_add(dx), pos.y, pos.z.saturating_add(dz));
        let delta = match fluid_at(world, table, neighbor_pos) {
            Some(neighbor) if neighbor.kind == sample.kind => own_level - i32::from(neighbor.level),
            Some(_) => 0,
            None => {
                if table.state(state_at(world, neighbor_pos)).is_solid() {
                    0
                } else {
                    let below = BlockPos::new(
                        neighbor_pos.x,
                        neighbor_pos.y.saturating_sub(1),
                        neighbor_pos.z,
                    );
                    match fluid_at(world, table, below) {
                        Some(below_fluid) if below_fluid.kind == sample.kind => {
                            own_level - (i32::from(below_fluid.level) - 8)
                        }
                        _ => 0,
                    }
                }
            }
        };
        if delta != 0 {
            flow_x += f64::from(dx * delta);
            flow_z += f64::from(dz * delta);
        }
    }
    let mut flow = DVec3::new(flow_x, 0.0, flow_z);
    if !sample.source && sample.level == 8 {
        let hits_wall = NEIGHBORS.iter().any(|&(dx, dz)| {
            let side = BlockPos::new(pos.x.saturating_add(dx), pos.y, pos.z.saturating_add(dz));
            let side_above = BlockPos::new(side.x, side.y.saturating_add(1), side.z);
            table.state(state_at(world, side)).is_solid()
                || table.state(state_at(world, side_above)).is_solid()
        });
        if hits_wall {
            flow = flow.normalize_or_zero();
            flow.y += FALLING_FLOW_DOWN;
        }
    }
    flow.normalize_or_zero()
}

#[must_use]
pub fn fluid_contact_at<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    bounds: &Aabb,
    eye: DVec3,
) -> FluidContact {
    let x0 = floor_block(bounds.min.x + FLUID_BOX_INSET);
    let x1 = floor_block(bounds.max.x - FLUID_BOX_INSET);
    let y0 = floor_block(bounds.min.y);
    let y1 = floor_block(bounds.max.y - COLLISION);
    let z0 = floor_block(bounds.min.z + FLUID_BOX_INSET);
    let z1 = floor_block(bounds.max.z - FLUID_BOX_INSET);
    let eye_cell = block_at(eye);
    let low = [x0.min(eye_cell.x), y0.min(eye_cell.y), z0.min(eye_cell.z)];
    let high = [x1.max(eye_cell.x), y1.max(eye_cell.y), z1.max(eye_cell.z)];
    if !any_section(world, low, high, |masks| masks.fluid) {
        return FluidContact::default();
    }
    let mut contact = FluidContact::default();
    if x0 <= x1 && y0 <= y1 && z0 <= z1 {
        for z in z0..=z1 {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let pos = BlockPos::new(x, y, z);
                    let Some(sample) = fluid_at(world, table, pos) else {
                        continue;
                    };
                    let cell_bottom = f64::from(y);
                    let fluid_top = cell_bottom + f64::from(sample.surface_height);
                    if bounds.min.y < fluid_top && bounds.max.y > cell_bottom {
                        let depth = fluid_top - bounds.min.y;
                        let mut flow = cell_flow(world, table, pos, sample);
                        if depth < 0.4 {
                            flow *= depth;
                        }
                        match sample.kind {
                            FluidKind::Water => {
                                contact.in_water = true;
                                contact.water_height = contact.water_height.max(depth);
                                contact.water_push += flow;
                                contact.water_cells = contact.water_cells.saturating_add(1);
                            }
                            FluidKind::Lava => {
                                contact.in_lava = true;
                                contact.lava_height = contact.lava_height.max(depth);
                                contact.lava_push += flow;
                                contact.lava_cells = contact.lava_cells.saturating_add(1);
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(sample) = fluid_at(world, table, eye_cell)
        && eye.y < f64::from(eye_cell.y) + f64::from(sample.surface_height)
    {
        match sample.kind {
            FluidKind::Water => contact.eyes_in_water = true,
            FluidKind::Lava => contact.eyes_in_lava = true,
        }
    }
    contact
}

pub fn update_fluid_contact<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    dimensions: Dimensions,
    body: &mut Body,
    apply_push: bool,
    is_player: bool,
    ultrawarm: bool,
) {
    let bounds = Aabb::of_body(body.position, dimensions.width, dimensions.height);
    let eye = DVec3::new(
        body.position.x,
        body.position.y + f64::from(dimensions.eye_height),
        body.position.z,
    );
    let contact = fluid_contact_at(view.world, &view.tables.collision, &bounds, eye);
    body.in_water = contact.in_water;
    body.in_lava = contact.in_lava;
    body.eyes_in_water = contact.eyes_in_water;
    body.eyes_in_lava = contact.eyes_in_lava;
    body.water_height = contact.water_height;
    body.lava_height = contact.lava_height;
    if contact.in_water {
        body.fall_distance = 0.0;
    } else if contact.in_lava {
        body.fall_distance *= 0.5;
    }
    if !apply_push {
        return;
    }
    if contact.water_cells > 0 {
        body.velocity += scaled_push(
            contact.water_push,
            contact.water_cells,
            WATER_FLOW_SCALE,
            is_player,
            body.velocity,
        );
    }
    if contact.lava_cells > 0 {
        let lava_scale = if ultrawarm {
            LAVA_FLOW_SCALE_NETHER
        } else {
            LAVA_FLOW_SCALE_OVERWORLD
        };
        body.velocity += scaled_push(
            contact.lava_push,
            contact.lava_cells,
            lava_scale,
            is_player,
            body.velocity,
        );
    }
}

fn scaled_push(mut push: DVec3, cells: u32, scale: f64, is_player: bool, velocity: DVec3) -> DVec3 {
    if push.length_squared() <= 0.0 || cells == 0 {
        return DVec3::ZERO;
    }
    if is_player {
        push /= f64::from(cells);
    } else {
        push = push.normalize();
    }
    push *= scale;
    if velocity.x.abs() < SMALL_HORIZONTAL
        && velocity.z.abs() < SMALL_HORIZONTAL
        && push.length() < MIN_PUSH_SPEED
    {
        push = push.normalize_or_zero() * MIN_PUSH_SPEED;
    }
    push
}

#[must_use]
pub fn fluid_falling_adjusted_y(
    gravity: f64,
    is_falling: bool,
    sprinting: bool,
    velocity_y: f64,
) -> f64 {
    if gravity == 0.0 || sprinting {
        return velocity_y;
    }
    let step = gravity / 16.0;
    if is_falling
        && (velocity_y - 0.005).abs() >= SMALL_HORIZONTAL
        && (velocity_y - step).abs() < SMALL_HORIZONTAL
    {
        -SMALL_HORIZONTAL
    } else {
        velocity_y - step
    }
}

#[must_use]
pub fn is_free_for_shore_step_out<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    mover: &Mover,
    body: &Body,
    offset: DVec3,
    scratch: &mut Scratch,
) -> bool {
    let shifted = Aabb::of_body(body.position, mover.width, mover.height).translate(offset);
    if intersects(
        view,
        &mover.query_entity(body),
        shifted,
        &mut scratch.entities,
    ) {
        return false;
    }
    !contains_fluid(view.world, &view.tables.collision, &shifted)
}

fn contains_fluid<W: CollisionWorld>(world: &W, table: &CollisionTable, bounds: &Aabb) -> bool {
    let x0 = floor_block(bounds.min.x + FLUID_BOX_INSET);
    let x1 = floor_block(bounds.max.x - FLUID_BOX_INSET);
    let y0 = floor_block(bounds.min.y);
    let y1 = floor_block(bounds.max.y - COLLISION);
    let z0 = floor_block(bounds.min.z + FLUID_BOX_INSET);
    let z1 = floor_block(bounds.max.z - FLUID_BOX_INSET);
    if !any_section(world, [x0, y0, z0], [x1, y1, z1], |masks| masks.fluid) {
        return false;
    }
    for z in z0..=z1 {
        for y in y0..=y1 {
            for x in x0..=x1 {
                let pos = BlockPos::new(x, y, z);
                if let Some(sample) = fluid_at(world, table, pos) {
                    let cell_bottom = f64::from(y);
                    let fluid_top = cell_bottom + f64::from(sample.surface_height);
                    if bounds.min.y < fluid_top && bounds.max.y > cell_bottom {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn apply_bubble_columns<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    dimensions: Dimensions,
    body: &mut Body,
    flying: bool,
) {
    if flying {
        return;
    }
    let bounds = Aabb::of_body(body.position, dimensions.width, dimensions.height).deflate(CLIP);
    let x0 = floor_block(bounds.min.x);
    let x1 = floor_block(bounds.max.x);
    let y0 = floor_block(bounds.min.y);
    let y1 = floor_block(bounds.max.y);
    let z0 = floor_block(bounds.min.z);
    let z1 = floor_block(bounds.max.z);
    if !any_section(view.world, [x0, y0, z0], [x1, y1, z1], |masks| masks.fluid) {
        return;
    }
    let table = &view.tables.collision;
    let mut found: Option<(BubbleColumnKind, bool)> = None;
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                let pos = BlockPos::new(x, y, z);
                let Some(sample) = fluid_at(view.world, table, pos) else {
                    continue;
                };
                let Some(kind) = sample.bubble_column else {
                    continue;
                };
                let above = BlockPos::new(x, y.saturating_add(1), z);
                let above_state = state_at(view.world, above);
                let at_surface = above_state == BlockStateId::AIR
                    && fluid_at(view.world, table, above).is_none();
                found = Some((kind, at_surface));
            }
        }
    }
    let Some((kind, at_surface)) = found else {
        return;
    };
    match (kind, at_surface) {
        (BubbleColumnKind::Up, true) => {
            body.velocity.y =
                (body.velocity.y + BUBBLE_SURFACE_UP_ACCEL).min(BUBBLE_SURFACE_UP_CAP);
            body.fall_distance = 0.0;
        }
        (BubbleColumnKind::Up, false) => {
            body.velocity.y = (body.velocity.y + BUBBLE_UP_ACCEL).min(BUBBLE_UP_CAP);
            body.fall_distance = 0.0;
        }
        (BubbleColumnKind::DragDown, true) => {
            body.velocity.y = (body.velocity.y - BUBBLE_DOWN_ACCEL).max(BUBBLE_SURFACE_DOWN_CAP);
        }
        (BubbleColumnKind::DragDown, false) => {
            body.velocity.y = (body.velocity.y - BUBBLE_DOWN_ACCEL).max(BUBBLE_DOWN_CAP);
        }
    }
}
