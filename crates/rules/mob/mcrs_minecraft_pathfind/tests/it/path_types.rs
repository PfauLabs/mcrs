use crate::fixture::{self, BLOCKS, SPECIAL, TYPES};
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_pathfind::{
    MalusTable, MobFlags, PathInputs, PathQueries, PathScratch, SearchRegion, SectionCache,
    StateFlags,
};
use mcrs_minecraft_physics_fixtures::TestWorld;
use mcrs_voxel::{BlockPos, BlockStateId};

#[test]
fn state_tables_bake_context_free_tops_and_preserve_supplied_flags() {
    for (state, top) in [
        (mcrs_voxel::BlockStateId::AIR, 0.0),
        (BLOCKS.stone, 1.0),
        (BLOCKS.bottom_slab, 0.5),
        (BLOCKS.fence, 1.5),
        (BLOCKS.scaffolding, 1.0),
        (BLOCKS.powder_snow, 0.0),
    ] {
        assert_eq!(TYPES.state(state).top, top);
    }
    let water = TYPES.state(BLOCKS.water);
    assert_eq!(water.kind, PathType::Water);
    assert_eq!(
        water.flags,
        StateFlags::FLOATABLE_FLUID.union(StateFlags::LAND_PATHFINDABLE)
    );
}

#[test]
fn block_types_read_the_floor_and_the_first_danger_in_visit_order() {
    #[derive(Clone, Copy)]
    struct Case<'a> {
        floor: PathType,
        state: PathType,
        around: &'a [(BlockPos, PathType)],
        y: i32,
        expected: PathType,
    }
    let base = Case {
        floor: PathType::Blocked,
        state: PathType::Open,
        around: &[],
        y: 1,
        expected: PathType::Walkable,
    };
    let cases = [
        base,
        Case {
            around: &[(BlockPos::new(0, 2, 0), PathType::Fire)],
            ..base
        },
        Case {
            floor: PathType::Fire,
            expected: PathType::Fire,
            ..base
        },
        Case {
            floor: PathType::DropDown,
            expected: PathType::OnTopOfDropDown,
            ..base
        },
        Case {
            state: PathType::DropDown,
            expected: PathType::DropDown,
            ..base
        },
        Case {
            around: &[(BlockPos::new(-1, 1, 0), PathType::Water)],
            expected: PathType::WaterBorder,
            ..base
        },
        Case {
            around: &[
                (BlockPos::new(-1, 0, -1), PathType::Water),
                (BlockPos::new(-1, 0, 0), PathType::Fire),
            ],
            expected: PathType::WaterBorder,
            ..base
        },
        Case {
            around: &[
                (BlockPos::new(-1, 2, 1), PathType::Water),
                (BlockPos::new(0, 0, -1), PathType::Damaging),
            ],
            expected: PathType::WaterBorder,
            ..base
        },
        Case {
            around: &[
                (BlockPos::new(-1, 0, 1), PathType::Damaging),
                (BlockPos::new(-1, 1, -1), PathType::Water),
            ],
            expected: PathType::DamagingInNeighbor,
            ..base
        },
        Case {
            y: 0,
            floor: PathType::Fire,
            expected: PathType::Open,
            ..base
        },
    ];
    for case in cases {
        let at = BlockPos::new(0, case.y, 0);
        let mut world = fixture::floor(case.y - 1, SPECIAL.id(case.floor).expect("special state"));
        world.set(at, SPECIAL.id(case.state).expect("special state"));
        for &(at, kind) in case.around {
            world.set(at, SPECIAL.id(kind).expect("special state"));
        }
        let mob = PathInputs::new(at, 0.6, 1.95);
        let region = SearchRegion::new(at, 16.0, 0..=16);
        let mut scratch = PathScratch::default();
        let mut sections = SectionCache::default();
        let mut queries = PathQueries::new(
            &world,
            &SPECIAL.types,
            &mob,
            &region,
            &mut scratch,
            &mut sections,
        )
        .expect("queries");
        assert_eq!(queries.block_path_type(at), case.expected);
    }
}

#[derive(Clone)]
struct MobCase<'a> {
    width: f32,
    floor: PathType,
    state: PathType,
    extra: &'a [(BlockPos, PathType)],
    flags: MobFlags,
    mob_y: i32,
    malus: MalusTable,
    expected: PathType,
}

impl Default for MobCase<'_> {
    fn default() -> Self {
        Self {
            width: 0.6,
            floor: PathType::Blocked,
            state: PathType::Open,
            extra: &[],
            flags: MobFlags::default(),
            mob_y: 1,
            malus: MalusTable::default(),
            expected: PathType::Walkable,
        }
    }
}

impl MobCase<'_> {
    fn check(self) {
        let at = BlockPos::new(0, 1, 0);
        let mut world = fixture::floor(0, SPECIAL.id(self.floor).expect("special state"));
        world.set(at, SPECIAL.id(self.state).expect("special state"));
        for &(at, kind) in self.extra {
            world.set(at, SPECIAL.id(kind).expect("special state"));
        }
        let mut mob = PathInputs::new(BlockPos::new(3, self.mob_y, 0), self.width, 1.95);
        mob.flags = self.flags;
        mob.malus = self.malus;
        let region = SearchRegion::new(at, 16.0, 0..=16);
        let mut scratch = PathScratch::default();
        let mut sections = SectionCache::default();
        let mut queries = PathQueries::new(
            &world,
            &SPECIAL.types,
            &mob,
            &region,
            &mut scratch,
            &mut sections,
        )
        .expect("queries");
        assert_eq!(queries.mob_path_type(at), self.expected);
    }
}

#[test]
fn mob_types_keep_a_dangerous_floor_and_apply_doors_and_rails() {
    for case in [
        MobCase {
            floor: PathType::Fire,
            expected: PathType::Fire,
            ..MobCase::default()
        },
        MobCase {
            state: PathType::DoorWoodClosed,
            expected: PathType::DoorWoodClosed,
            ..MobCase::default()
        },
        MobCase {
            state: PathType::DoorWoodClosed,
            flags: MobFlags::default().union(MobFlags::OPEN_DOORS),
            expected: PathType::WalkableDoor,
            ..MobCase::default()
        },
        MobCase {
            state: PathType::DoorWoodClosed,
            flags: MobFlags::OPEN_DOORS,
            expected: PathType::DoorWoodClosed,
            ..MobCase::default()
        },
        MobCase {
            state: PathType::DoorOpen,
            flags: MobFlags::default().without(MobFlags::PASS_DOORS),
            expected: PathType::Blocked,
            ..MobCase::default()
        },
        MobCase {
            state: PathType::DoorOpen,
            expected: PathType::DoorOpen,
            ..MobCase::default()
        },
        MobCase {
            state: PathType::Rail,
            expected: PathType::UnpassableRail,
            ..MobCase::default()
        },
        MobCase {
            state: PathType::Rail,
            extra: &[(BlockPos::new(3, 1, 0), PathType::Rail)],
            expected: PathType::Rail,
            ..MobCase::default()
        },
        MobCase {
            state: PathType::Rail,
            mob_y: 2,
            extra: &[(BlockPos::new(3, 1, 0), PathType::Rail)],
            expected: PathType::Rail,
            ..MobCase::default()
        },
    ] {
        case.check();
    }
}

#[test]
fn mob_types_apply_volume_costs_over_f32_cell_counts() {
    let wide = MobCase {
        width: 1.2,
        extra: &[(BlockPos::new(1, 0, 0), PathType::Fire)],
        expected: PathType::BigMobsCloseToDanger,
        ..MobCase::default()
    };
    for case in [
        wide.clone(),
        MobCase {
            width: 1.0_f32.next_down(),
            ..wide.clone()
        },
        MobCase {
            width: 1.0_f32.next_down().next_down(),
            expected: PathType::FireInNeighbor,
            ..wide
        },
        MobCase {
            width: 1.2,
            state: PathType::Water,
            extra: &[(BlockPos::new(1, 1, 0), PathType::Fire)],
            malus: MalusTable::new([(PathType::Fire, 8.0)]),
            expected: PathType::Fire,
            ..MobCase::default()
        },
        MobCase {
            width: 1.2,
            state: PathType::PowderSnow,
            extra: &[(BlockPos::new(1, 1, 0), PathType::Fence)],
            expected: PathType::Fence,
            ..MobCase::default()
        },
        MobCase {
            width: 1.2,
            state: PathType::Leaves,
            extra: &[(BlockPos::new(1, 1, 0), PathType::PowderSnow)],
            expected: PathType::PowderSnow,
            ..MobCase::default()
        },
    ] {
        case.check();
    }
}

#[test]
fn region_reads_include_whole_chunks_and_treat_unloaded_or_missing_states_as_air() {
    struct Case {
        at: BlockPos,
        unloaded: bool,
        missing: bool,
        expected: PathType,
    }
    let cases = [
        Case {
            at: BlockPos::new(15, 1, 0),
            unloaded: false,
            missing: false,
            expected: PathType::Blocked,
        },
        Case {
            at: BlockPos::new(16, 1, 0),
            unloaded: false,
            missing: false,
            expected: PathType::Open,
        },
        Case {
            at: BlockPos::new(0, 1, 0),
            unloaded: false,
            missing: false,
            expected: PathType::Blocked,
        },
        Case {
            at: BlockPos::new(0, 1, 0),
            unloaded: true,
            missing: false,
            expected: PathType::Open,
        },
        Case {
            at: BlockPos::new(0, -1, 0),
            unloaded: false,
            missing: false,
            expected: PathType::Open,
        },
        Case {
            at: BlockPos::new(0, 5, 0),
            unloaded: false,
            missing: false,
            expected: PathType::Open,
        },
        Case {
            at: BlockPos::new(0, 1, 0),
            unloaded: false,
            missing: true,
            expected: PathType::Open,
        },
    ];
    let mob = PathInputs::new(BlockPos::new(0, 1, 0), 0.6, 1.95);
    let region = SearchRegion::new(mob.block_position, 0.0, 0..=4);
    let mut worlds = Vec::new();
    for case in &cases {
        let mut world = TestWorld::new();
        let state = if case.missing {
            BlockStateId::checked(u16::MAX, usize::from(u16::MAX) + 1)
                .expect("state outside the path type table")
        } else {
            BLOCKS.stone
        };
        world.set(case.at, state);
        if case.unloaded {
            world.unload_chunk(0, 0);
        }
        worlds.push(world);
    }
    let mut scratch = PathScratch::default();
    for (case, world) in cases.iter().zip(&worlds) {
        let mut sections = SectionCache::default();
        let mut queries =
            PathQueries::new(world, &TYPES, &mob, &region, &mut scratch, &mut sections)
                .expect("queries");
        assert_eq!(queries.block_path_type(case.at), case.expected);
    }
}
