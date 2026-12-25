use glam::DVec3;
use glam::IVec3;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;

use crate::CollisionSection;
use crate::CollisionWorld;
use crate::SectionLookup;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::Axis;
use mcrs_minecraft_collision_shape::CollisionTable;
use mcrs_minecraft_collision_shape::ShapeClass;

const UNIT_CUBE: Aabb = Aabb::new(DVec3::ZERO, DVec3::ONE);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathStop {
    Block(BlockHit),
    Unloaded(DVec3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockHit {
    pub block: BlockPos,
    pub point: DVec3,
    pub axis: Option<Axis>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SegmentEntry {
    pub at: f64,
    pub axis: Option<Axis>,
}

#[must_use]
pub fn sight_clear<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    from: DVec3,
    to: DVec3,
) -> bool {
    let delta = to - from;
    walk_cells(world, from, delta, |cell, state| {
        let class = match state {
            CellState::Outside => ShapeClass::Empty,
            CellState::Unloaded => ShapeClass::FullCube,
            CellState::Block(state) => table.state(state).class,
        };
        let relative = from - cell.as_dvec3();
        table
            .shape_without_context(class)
            .is_some_and(|shape| {
                shape.any_box(|min, max| {
                    segment_entry(relative, delta, &Aabb::new(min, max)).is_some()
                })
            })
            .then_some(())
    })
    .is_none()
}

#[must_use]
pub fn path_stop<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    from: DVec3,
    to: DVec3,
) -> Option<PathStop> {
    let delta = to - from;
    walk_cells(world, from, delta, |cell, state| {
        let relative = from - cell.as_dvec3();
        let state = match state {
            CellState::Outside => return None,
            CellState::Unloaded => {
                let entry = segment_entry(relative, delta, &UNIT_CUBE)?;
                let point = entry_point(from, delta, cell, entry, &UNIT_CUBE);
                return Some(PathStop::Unloaded(point));
            }
            CellState::Block(state) => state,
        };
        let shape = table.shape_without_context(table.state(state).class)?;
        let mut nearest: Option<(SegmentEntry, Aabb)> = None;
        shape.any_box(|min, max| {
            let bounds = Aabb::new(min, max);
            if let Some(entry) = segment_entry(relative, delta, &bounds)
                && nearest.is_none_or(|(nearest, _)| entry.at < nearest.at)
            {
                nearest = Some((entry, bounds));
            }
            false
        });
        nearest.map(|(entry, bounds)| {
            PathStop::Block(BlockHit {
                block: BlockPos::new(cell.x, cell.y, cell.z),
                point: entry_point(from, delta, cell, entry, &bounds),
                axis: entry.axis,
            })
        })
    })
}

fn entry_point(
    from: DVec3,
    delta: DVec3,
    cell: IVec3,
    entry: SegmentEntry,
    bounds: &Aabb,
) -> DVec3 {
    let point = from + delta * entry.at;
    let Some(axis) = entry.axis else {
        return point;
    };
    let face = if axis.of(delta) > 0.0 {
        bounds.min
    } else {
        bounds.max
    };
    axis.with(point, axis.of(cell.as_dvec3() + face))
}

#[derive(Clone, Copy)]
enum CellState {
    Outside,
    Unloaded,
    Block(BlockStateId),
}

fn walk_cells<W: CollisionWorld, T>(
    world: &W,
    start: DVec3,
    delta: DVec3,
    mut visit: impl FnMut(IVec3, CellState) -> Option<T>,
) -> Option<T> {
    if !(start.is_finite() && delta.is_finite()) {
        return None;
    }
    let mut cell = start.floor().as_ivec3();
    let last = (start + delta).floor().as_ivec3();
    let crossed = |last: i32, cell: i32| last.checked_sub(cell)?.checked_abs();
    let blocks_crossed = crossed(last.x, cell.x)?
        .checked_add(crossed(last.y, cell.y)?)?
        .checked_add(crossed(last.z, cell.z)?)?;
    let step = IVec3::new(sign(delta.x), sign(delta.y), sign(delta.z));
    let inverse = delta.abs().recip();
    let first_edge = |position: f64, delta: f64, inverse: f64| {
        if delta == 0.0 {
            f64::INFINITY
        } else if delta > 0.0 {
            (position.floor() + 1.0 - position) * inverse
        } else {
            (position - position.floor()) * inverse
        }
    };
    let mut next = DVec3::new(
        first_edge(start.x, delta.x, inverse.x),
        first_edge(start.y, delta.y, inverse.y),
        first_edge(start.z, delta.z, inverse.z),
    );
    let mut section: Option<(SectionPos, SectionLookup<W::Section<'_>>)> = None;
    for _ in 0..=blocks_crossed {
        let at = BlockPos::new(cell.x, cell.y, cell.z);
        let section_pos = SectionPos::from(at);
        if section.as_ref().is_none_or(|(pos, _)| *pos != section_pos) {
            section = Some((section_pos, world.section(section_pos)));
        }
        let state = match section.as_ref().map(|(_, lookup)| lookup) {
            None | Some(SectionLookup::Outside) => CellState::Outside,
            Some(SectionLookup::Unloaded) => CellState::Unloaded,
            Some(SectionLookup::Loaded(blocks)) => {
                CellState::Block(blocks.state(LocalPos::from(at)))
            }
        };
        if let Some(found) = visit(cell, state) {
            return Some(found);
        }
        if cell == last {
            break;
        }
        if next.x <= next.y && next.x <= next.z {
            cell.x = cell.x.saturating_add(step.x);
            next.x += inverse.x;
        } else if next.y <= next.z {
            cell.y = cell.y.saturating_add(step.y);
            next.y += inverse.y;
        } else {
            cell.z = cell.z.saturating_add(step.z);
            next.z += inverse.z;
        }
    }
    None
}

#[must_use]
pub fn sign(value: f64) -> i32 {
    if value > 0.0 {
        1
    } else if value < 0.0 {
        -1
    } else {
        0
    }
}

#[must_use]
pub fn segment_entry(start: DVec3, delta: DVec3, bounds: &Aabb) -> Option<SegmentEntry> {
    if !(start.is_finite() && delta.is_finite()) {
        return None;
    }
    let mut entry = SegmentEntry {
        at: 0.0,
        axis: None,
    };
    let mut far = 1.0_f64;
    for axis in Axis::ALL {
        let (start, delta) = (axis.of(start), axis.of(delta));
        let (min, max) = (axis.of(bounds.min), axis.of(bounds.max));
        if delta == 0.0 {
            if start < min || start > max {
                return None;
            }
            continue;
        }
        let low = (min - start) / delta;
        let high = (max - start) / delta;
        let near = low.min(high);
        if near > entry.at || (near == 0.0 && entry.axis.is_none()) {
            entry = SegmentEntry {
                at: near,
                axis: Some(axis),
            };
        }
        far = far.min(low.max(high));
        if entry.at > far || far == 0.0 {
            return None;
        }
    }
    Some(entry)
}
