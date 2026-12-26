use core::ops::RangeInclusive;

use mcrs_minecraft_collision_shape::{BlockFlags, CollisionTable, StateCollision};
use mcrs_minecraft_collision_world::{CollisionWorld, SectionLookup, state_at};
use mcrs_voxel::{BlockPos, SectionPos};

pub fn ground_target<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    build_height: RangeInclusive<i32>,
    target: BlockPos,
) -> Option<BlockPos> {
    let (low, high) = build_height.into_inner();
    if low > high {
        return None;
    }
    let level = SectionPos::from(at_level(target, target.y.clamp(low, high)));
    if !matches!(world.section(level), SectionLookup::Loaded(_)) {
        return None;
    }
    let holds = |y: i32, flag: BlockFlags| {
        let state = if (low..=high).contains(&y) {
            table.state(state_at(world, at_level(target, y)))
        } else {
            StateCollision::AIR
        };
        state.flags.contains(flag)
    };
    let mut y = target.y;
    if holds(y, BlockFlags::AIR) {
        let top = y.saturating_sub(1).min(high);
        if let Some(floor) = (low..=top)
            .rev()
            .find(|&below| !holds(below, BlockFlags::AIR))
        {
            return Some(at_level(target, floor.saturating_add(1)));
        }
        y = (y.saturating_add(1).max(low)..=high)
            .find(|&above| !holds(above, BlockFlags::AIR))
            .unwrap_or(high.saturating_add(1));
    }
    while holds(y, BlockFlags::LEGACY_SOLID) {
        y = y.checked_add(1)?;
    }
    Some(at_level(target, y))
}

fn at_level(target: BlockPos, y: i32) -> BlockPos {
    BlockPos::new(target.x, y, target.z)
}
