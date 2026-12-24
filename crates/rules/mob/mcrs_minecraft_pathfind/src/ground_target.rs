use core::ops::RangeInclusive;

use mcrs_minecraft_collision_world::{CollisionSection, CollisionWorld, SectionLookup};
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};

use crate::path_type_table::PathState;
use crate::{PathTypeTable, StateFlags};

pub fn ground_target<W: CollisionWorld>(
    world: &W,
    types: &PathTypeTable,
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
    let mut section = None;
    let mut holds = |y: i32, flag: StateFlags| {
        let at = at_level(target, y);
        let pos = SectionPos::from(at);
        if !section.as_ref().is_some_and(|(held, _)| *held == pos) {
            section = Some((pos, world.section(pos)));
        }
        let state = match &section {
            Some((_, SectionLookup::Loaded(section))) if (low..=high).contains(&y) => {
                types.state(section.state(LocalPos::from(at)))
            }
            _ => PathState::AIR,
        };
        state.flags.contains(flag)
    };
    let mut y = target.y;
    if holds(y, StateFlags::AIR) {
        let top = y.saturating_sub(1).min(high);
        if let Some(floor) = (low..=top)
            .rev()
            .find(|&below| !holds(below, StateFlags::AIR))
        {
            return Some(at_level(target, floor.saturating_add(1)));
        }
        y = (y.saturating_add(1).max(low)..=high)
            .find(|&above| !holds(above, StateFlags::AIR))
            .unwrap_or(high.saturating_add(1));
    }
    while holds(y, StateFlags::SOLID) {
        y = y.saturating_add(1);
    }
    Some(at_level(target, y))
}

fn at_level(target: BlockPos, y: i32) -> BlockPos {
    BlockPos::new(target.x, y, target.z)
}
