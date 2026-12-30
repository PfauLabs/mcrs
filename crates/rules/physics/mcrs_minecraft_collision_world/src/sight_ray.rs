use glam::DVec3;
use glam::IVec3;
use mcrs_voxel::BlockPos;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;

use crate::CollisionSection;
use crate::CollisionWorld;
use crate::SectionLookup;
use mcrs_minecraft_collision_shape::CollisionTable;
use mcrs_minecraft_collision_shape::ShapeClass;

#[must_use]
pub fn sight_clear<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    from: DVec3,
    to: DVec3,
) -> bool {
    let delta = to - from;
    let mut section: Option<(SectionPos, SectionLookup<W::Section<'_>>)> = None;
    !cells_on_segment(from, to).any(|at| {
        let section_pos = SectionPos::from(at);
        if section.as_ref().is_none_or(|(pos, _)| *pos != section_pos) {
            section = Some((section_pos, world.section(section_pos)));
        }
        let class = match section.as_ref().map(|(_, lookup)| lookup) {
            None | Some(SectionLookup::Outside) => ShapeClass::Empty,
            Some(SectionLookup::Unloaded) => ShapeClass::FullCube,
            Some(SectionLookup::Loaded(blocks)) => {
                table.state(blocks.state(LocalPos::from(at))).class
            }
        };
        let relative = from - at.as_ivec3().as_dvec3();
        table
            .shape_without_context(class)
            .is_some_and(|shape| shape.any_box(|min, max| segment_hits(relative, delta, min, max)))
    })
}

pub fn cells_on_segment(from: DVec3, to: DVec3) -> impl Iterator<Item = BlockPos> {
    let delta = to - from;
    let mut cell = from.floor().as_ivec3();
    let last = (from + delta).floor().as_ivec3();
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
        first_edge(from.x, delta.x, inverse.x),
        first_edge(from.y, delta.y, inverse.y),
        first_edge(from.z, delta.z, inverse.z),
    );
    let blocks_crossed = (last - cell).abs().element_sum();
    let mut left = blocks_crossed.saturating_add(1);
    core::iter::from_fn(move || {
        if left <= 0 {
            return None;
        }
        left -= 1;
        let at = BlockPos::new(cell.x, cell.y, cell.z);
        if cell == last {
            left = 0;
        } else if next.x <= next.y && next.x <= next.z {
            cell.x = cell.x.saturating_add(step.x);
            next.x += inverse.x;
        } else if next.y <= next.z {
            cell.y = cell.y.saturating_add(step.y);
            next.y += inverse.y;
        } else {
            cell.z = cell.z.saturating_add(step.z);
            next.z += inverse.z;
        }
        Some(at)
    })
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
pub fn segment_hits(start: DVec3, delta: DVec3, min: DVec3, max: DVec3) -> bool {
    let mut near = 0.0_f64;
    let mut far = 1.0_f64;
    for ((start, delta), (min, max)) in start
        .to_array()
        .into_iter()
        .zip(delta.to_array())
        .zip(min.to_array().into_iter().zip(max.to_array()))
    {
        if delta == 0.0 {
            if start < min || start > max {
                return false;
            }
            continue;
        }
        let low = (min - start) / delta;
        let high = (max - start) / delta;
        near = near.max(low.min(high));
        far = far.min(low.max(high));
        if near > far {
            return false;
        }
    }
    true
}
