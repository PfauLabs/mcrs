use core::ops::RangeInclusive;

use mcrs_minecraft_collision_shape::{BlockFlags, CollisionTable};
use mcrs_minecraft_collision_world::{CollisionSection, CollisionWorld, SectionLookup};
use mcrs_voxel::{BlockPos, BlockStateId, LocalPos, SectionPos};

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
    let mut level = SectionPos::from(at_level(target, target.y.clamp(low, high)));
    let mut section = world.section(level);
    if !matches!(section, SectionLookup::Loaded(_)) {
        return None;
    }
    let mut holds = |y: i32, flag: BlockFlags| {
        let at = at_level(target, y);
        if level != SectionPos::from(at) {
            level = SectionPos::from(at);
            section = world.section(level);
        }
        let state = match &section {
            SectionLookup::Loaded(section) if (low..=high).contains(&y) => {
                section.state(LocalPos::from(at))
            }
            _ => BlockStateId::AIR,
        };
        table.state(state).flags.contains(flag)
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
