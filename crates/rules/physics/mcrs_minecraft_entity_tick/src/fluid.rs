use glam::DVec3;
use glam::IVec3;
use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::CLIP;
use mcrs_minecraft_collision_shape::StateCollision;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::SectionLookup;
use mcrs_minecraft_collision_world::any_section;
use mcrs_minecraft_collision_world::floor_block;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::fluid_level_height;
use mcrs_minecraft_core::fluid_surface_height;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::FluidContact;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_pose::Dimensions;
use mcrs_voxel::BlockPos;
use mcrs_voxel::SectionPos;

const INSET: f64 = 0.001;
const LOADED_MARGIN: f64 = 1.0;
const SHALLOW: f64 = 0.4;
const EDGE_DROP: f32 = 0.888_888_9;
const WALL_PULL: DVec3 = DVec3::new(0.0, -6.0, 0.0);
const WATER_CURRENT: f64 = 0.014;
pub const LAVA_CURRENT: f64 = 0.002_333_333_333_333_333_5;
pub const FAST_LAVA_CURRENT: f64 = 0.007;
const SLOW_SQUARED: f64 = 9.0e-6;
const LEAST_PUSH: f64 = 0.004_500_000_000_000_000_5;

const SIDES: [(Direction, BlockFlags); 4] = [
    (Direction::North, BlockFlags::FLUID_WALL_NORTH),
    (Direction::South, BlockFlags::FLUID_WALL_SOUTH),
    (Direction::West, BlockFlags::FLUID_WALL_WEST),
    (Direction::East, BlockFlags::FLUID_WALL_EAST),
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Immersion {
    height: f64,
    flow: DVec3,
}

impl Immersion {
    fn push(&self, strength: f64) -> DVec3 {
        if self.flow.length_squared() < CLIP {
            DVec3::ZERO
        } else {
            normalized(self.flow) * strength
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Current {
    Pushes,
    Ignored,
}

pub(crate) fn enter_fluids<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    row: &MotionRow,
    dimensions: Dimensions,
    lava_current: f64,
    body: &mut BodyState,
) {
    let current = if row.pushed_by_current {
        Current::Pushes
    } else {
        Current::Ignored
    };
    let (water, lava) = immersions(view, body.position, dimensions, current);
    body.fluid = contact(&water, &lava);
    if body.fluid.in_water() || body.fluid.in_lava() {
        let push = water.push(WATER_CURRENT) + lava.push(lava_current);
        body.velocity += least_push(push, body.velocity);
    }
}

pub(crate) fn fluid_contact<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    position: DVec3,
    dimensions: Dimensions,
) -> FluidContact {
    let (water, lava) = immersions(view, position, dimensions, Current::Ignored);
    contact(&water, &lava)
}

fn contact(water: &Immersion, lava: &Immersion) -> FluidContact {
    FluidContact {
        water_height: water.height,
        lava_height: lava.height,
        ..FluidContact::default()
    }
}

fn immersions<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    position: DVec3,
    dimensions: Dimensions,
    current: Current,
) -> (Immersion, Immersion) {
    let bounds = fluid_box(position, dimensions);
    let (low, high) = cells(&bounds);
    if !any_section(view.world, low, high, |masks| masks.fluid) {
        return Default::default();
    }
    let mut water = Immersion::default();
    let mut lava = Immersion::default();
    for x in low[0]..=high[0] {
        for y in low[1]..=high[1] {
            for z in low[2]..=high[2] {
                let at = BlockPos::new(x, y, z);
                let cell = state(view, at);
                if !cell.flags.contains(BlockFlags::FLUID) {
                    continue;
                }
                let surface = f64::from(y) + surface_height(view, &cell, at);
                if surface < bounds.min.y {
                    continue;
                }
                let fluid = if cell.flags.contains(BlockFlags::WATER) {
                    &mut water
                } else {
                    &mut lava
                };
                fluid.height = fluid.height.max(surface - position.y);
                if current == Current::Pushes {
                    let flow = flow(view, &cell, at);
                    fluid.flow += if fluid.height < SHALLOW {
                        flow * fluid.height
                    } else {
                        flow
                    };
                }
            }
        }
    }
    let touched = water.height > 0.0 || lava.height > 0.0;
    if !touched || !surroundings_loaded(view.world, &bounds) {
        return Default::default();
    }
    (water, lava)
}

pub(crate) fn fluid_box(position: DVec3, dimensions: Dimensions) -> Aabb {
    Aabb::of_body(position, dimensions.width, dimensions.height).deflate(INSET)
}

pub(crate) fn overlaps_fluid<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    bounds: &Aabb,
) -> bool {
    let (low, high) = cells(bounds);
    any_section(view.world, low, high, |masks| masks.fluid)
        && (low[1]..=high[1]).any(|y| {
            (low[2]..=high[2]).any(|z| {
                (low[0]..=high[0]).any(|x| {
                    state(view, BlockPos::new(x, y, z))
                        .flags
                        .contains(BlockFlags::FLUID)
                })
            })
        })
}

pub(crate) fn surface_height<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    cell: &StateCollision,
    at: BlockPos,
) -> f64 {
    let above = state(view, at + IVec3::Y);
    f64::from(fluid_surface_height(
        cell.fluid_amount,
        above.holds_fluid_of(cell),
    ))
}

pub(crate) fn normalized(vector: DVec3) -> DVec3 {
    let length = vector.length();
    if length < CLIP {
        DVec3::ZERO
    } else {
        vector / length
    }
}

fn flow<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    cell: &StateCollision,
    at: BlockPos,
) -> DVec3 {
    let height = fluid_level_height(cell.fluid_amount);
    let falls = cell.flags.contains(BlockFlags::FALLING_FLUID);
    let mut sum = DVec3::ZERO;
    let mut beside_wall = false;
    for (side, wall) in SIDES {
        let side = side.normal();
        let beside_at = at + side;
        let beside = state(view, beside_at);
        let drop = if beside.holds_fluid_of(cell) {
            height - fluid_level_height(beside.fluid_amount)
        } else if beside
            .flags
            .intersects(BlockFlags::FLUID | BlockFlags::BLOCKS_FLUID_FLOW)
        {
            0.0
        } else {
            let below = state(view, beside_at - IVec3::Y);
            if below.holds_fluid_of(cell) {
                height - (fluid_level_height(below.fluid_amount) - EDGE_DROP)
            } else {
                0.0
            }
        };
        sum += side.as_dvec3() * f64::from(drop);
        if falls {
            let is_wall =
                |block: &StateCollision| block.flags.contains(wall) && !block.holds_fluid_of(cell);
            beside_wall |= is_wall(&beside) || is_wall(&state(view, beside_at + IVec3::Y));
        }
    }
    if beside_wall {
        sum = normalized(sum) + WALL_PULL;
    }
    normalized(sum)
}

fn least_push(push: DVec3, velocity: DVec3) -> DVec3 {
    let pushed = velocity + push;
    let slow = pushed.x * pushed.x + pushed.z * pushed.z < SLOW_SQUARED;
    let length = push.length();
    if slow && length > CLIP && length < LEAST_PUSH {
        normalized(push) * LEAST_PUSH
    } else {
        push
    }
}

pub(crate) fn surroundings_loaded<W: CollisionWorld>(world: &W, bounds: &Aabb) -> bool {
    let margin = DVec3::new(LOADED_MARGIN, 0.0, LOADED_MARGIN);
    let (low, high) = cells(&Aabb::new(bounds.min - margin, bounds.max + margin));
    let y = low[1] >> 4;
    (low[0] >> 4..=high[0] >> 4).all(|x| {
        (low[2] >> 4..=high[2] >> 4).all(|z| {
            !matches!(
                world.section(SectionPos::new(x, y, z)),
                SectionLookup::Unloaded
            )
        })
    })
}

fn cells(bounds: &Aabb) -> ([i32; 3], [i32; 3]) {
    (
        bounds.min.to_array().map(floor_block),
        bounds
            .max
            .to_array()
            .map(|high| floor_block(high.ceil()).saturating_sub(1)),
    )
}

fn state<W: CollisionWorld, B: BodyView>(view: View<'_, W, B>, at: BlockPos) -> StateCollision {
    view.tables.collision.state(state_at(view.world, at))
}
