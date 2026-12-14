use crate::malus_table::TYPES;
use crate::path_type_table::PathState;
use crate::{MobFlags, PathInputs, PathScratch, PathTypeTable, SearchRegion};
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_collision_world::{CollisionSection, CollisionWorld, SectionLookup};
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};

pub struct PathQueries<'a, 'w, W: CollisionWorld + 'w> {
    pub(crate) world: &'w W,
    pub(crate) types: &'a PathTypeTable,
    pub(crate) mob: &'a PathInputs,
    pub(crate) region: &'a SearchRegion,
    pub(crate) scratch: &'a mut PathScratch<W::Section<'w>>,
}

impl<'a, 'w, W: CollisionWorld> PathQueries<'a, 'w, W> {
    pub fn new(
        world: &'w W,
        types: &'a PathTypeTable,
        mob: &'a PathInputs,
        region: &'a SearchRegion,
        scratch: &'a mut PathScratch<W::Section<'w>>,
    ) -> Option<Self> {
        if !mob.width.is_finite()
            || mob.width <= 0.0
            || !mob.height.is_finite()
            || mob.height <= 0.0
            || mob.width + 1.0 >= i32::MAX as f32
            || mob.height + 1.0 >= i32::MAX as f32
            || region.min_y > region.max_y
        {
            return None;
        }
        scratch.clear();
        Some(Self {
            world,
            types,
            mob,
            region,
            scratch,
        })
    }

    pub(crate) fn load_section(&mut self, at: SectionPos) -> usize {
        let holds =
            |entry: &Option<(SectionPos, _)>| entry.as_ref().is_some_and(|(pos, _)| *pos == at);
        let last = self.scratch.last_section;
        if self.scratch.sections.get(last).is_some_and(holds) {
            return last;
        }
        let slot = if let Some(slot) = self.scratch.sections.iter().position(holds) {
            slot
        } else {
            let slot = self.scratch.next_section;
            self.scratch.next_section = (slot + 1) % 64;
            if let Some(entry) = self.scratch.sections.get_mut(slot) {
                *entry = Some((at, self.world.section(at)));
            }
            slot
        };
        self.scratch.last_section = slot;
        slot
    }

    pub(crate) fn state(&mut self, at: BlockPos) -> PathState {
        if !self.region.contains(at) {
            return PathState::AIR;
        }
        let slot = self.load_section(SectionPos::from(at));
        match self.scratch.sections.get(slot) {
            Some(Some((_, SectionLookup::Loaded(section)))) => {
                self.types.state(section.state(LocalPos::from(at)))
            }
            _ => PathState::AIR,
        }
    }
}
impl<W: CollisionWorld> PathQueries<'_, '_, W> {
    pub fn block_path_type(&mut self, at: BlockPos) -> PathType {
        if let Some(&kind) = self.scratch.block_types.get(&at) {
            return kind;
        }
        let kind = self.compute_block_type(at);
        self.scratch.block_types.insert(at, kind);
        kind
    }
    fn compute_block_type(&mut self, at: BlockPos) -> PathType {
        let kind = self.state(at).kind;
        if kind != PathType::Open || at.y == self.region.min_y {
            return kind;
        }
        if let Some(kind) = PathType::over(self.state(at.below()).kind) {
            return kind;
        }
        if self.columns_around_are_safe(at) {
            return PathType::Walkable;
        }
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if (dx != 0 || dz != 0)
                        && let Some(kind) = self.state(at.offset(dx, dy, dz)).kind.as_neighbour()
                    {
                        return kind;
                    }
                }
            }
        }
        PathType::Walkable
    }
    fn columns_around_are_safe(&mut self, at: BlockPos) -> bool {
        for dx in -1..=1 {
            for dz in -1..=1 {
                if (dx != 0 || dz != 0) && !self.column_is_safe(at.offset(dx, 0, dz)) {
                    return false;
                }
            }
        }
        true
    }
    fn column_is_safe(&mut self, at: BlockPos) -> bool {
        if let Some(&safe) = self.scratch.safe_columns.get(&at) {
            return safe;
        }
        let safe = (-1..=1).all(|dy| {
            self.state(at.offset(0, dy, 0))
                .kind
                .as_neighbour()
                .is_none()
        });
        self.scratch.safe_columns.insert(at, safe);
        safe
    }
}
impl<W: CollisionWorld> PathQueries<'_, '_, W> {
    pub fn mob_path_type(&mut self, at: BlockPos) -> PathType {
        if let Some(&kind) = self.scratch.mob_types.get(&at) {
            return kind;
        }
        let kind = self.compute_mob_type(at);
        self.scratch.mob_types.insert(at, kind);
        kind
    }
    fn compute_mob_type(&mut self, at: BlockPos) -> PathType {
        let width = (self.mob.width + 1.0).floor() as i32;
        let height = (self.mob.height + 1.0).floor() as i32;
        let mut set = 0_u32;
        for dx in 0..width {
            for dy in 0..height {
                for dz in 0..width {
                    let mut kind = self.block_path_type(at.offset(dx, dy, dz));
                    if kind == PathType::DoorWoodClosed
                        && self
                            .mob
                            .flags
                            .contains(MobFlags::OPEN_DOORS.union(MobFlags::PASS_DOORS))
                    {
                        kind = PathType::WalkableDoor;
                    }
                    if kind == PathType::DoorOpen && !self.mob.flags.contains(MobFlags::PASS_DOORS)
                    {
                        kind = PathType::Blocked;
                    }
                    if kind == PathType::Rail
                        && self.block_path_type(self.mob.block_position) != PathType::Rail
                        && self.block_path_type(self.mob.block_position.below()) != PathType::Rail
                    {
                        kind = PathType::UnpassableRail;
                    }
                    set |= 1 << kind as u32;
                }
            }
        }
        if set.count_ones() == 1 {
            return TYPES
                .get(set.trailing_zeros() as usize)
                .copied()
                .unwrap_or(PathType::Blocked);
        }
        for kind in [PathType::Fence, PathType::UnpassableRail] {
            if set & (1 << kind as u32) != 0 {
                return kind;
            }
        }
        let mut highest = PathType::Blocked;
        let mut malus = self.mob.malus.get(highest);
        for kind in TYPES {
            if set & (1 << kind as u32) == 0 {
                continue;
            }
            let value = self.mob.malus.get(kind);
            if value < 0.0 {
                return kind;
            }
            if value >= malus {
                highest = kind;
                malus = value;
            }
        }
        let centre = self.block_path_type(at);
        if width > 1
            && self.mob.malus.get(centre) < malus
            && self.mob.malus.get(PathType::BigMobsCloseToDanger) < malus
        {
            return PathType::BigMobsCloseToDanger;
        }
        if width == 1 && centre == PathType::Open && highest != PathType::Open && malus == 0.0 {
            return PathType::Open;
        }
        highest
    }
}
