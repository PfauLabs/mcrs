use criterion::Criterion;
use glam::DVec3;
use mcrs_minecraft_collision_shape::{Aabb, PathType};
use mcrs_minecraft_path::Path;
use mcrs_minecraft_path::PathStatus;
use mcrs_minecraft_pathfind::{
    GroundEvaluator, MalusTable, MobInputs, PathSearch, SearchLimits, SearchRegion, SearchScratch,
};
use mcrs_minecraft_physics_fixtures::TestFixture;
use mcrs_voxel::{BlockPos, BlockStateId};
use std::hint::black_box;

#[path = "../tests/it/dense_world.rs"]
mod dense_world;
#[path = "../tests/it/special.rs"]
mod special;

use dense_world::DenseWorld;
use special::Special;

const LAYOUT_EXTENT: i32 = 40;
const MAZE_WALLS: [MazeWall; 4] = [
    MazeWall { x: 4, gap_z: 3 },
    MazeWall { x: 8, gap_z: -3 },
    MazeWall { x: 12, gap_z: 3 },
    MazeWall { x: 16, gap_z: -3 },
];
const HILL_PROFILE: [i32; 4] = [0, 1, 2, 1];

struct MazeWall {
    x: i32,
    gap_z: i32,
}

struct Scenario {
    name: &'static str,
    world: fn(&Special) -> Option<DenseWorld>,
    start_y: f64,
    width: f32,
    height: f32,
    target: BlockPos,
    budget: usize,
    expected_pops: usize,
    expected_status: PathStatus,
}

fn floor_world(special: &Special) -> Option<DenseWorld> {
    let mut world = DenseWorld::new(3);
    world.fill(
        BlockPos::new(-LAYOUT_EXTENT, 0, -LAYOUT_EXTENT),
        BlockPos::new(LAYOUT_EXTENT, 0, LAYOUT_EXTENT),
        special.id(PathType::Blocked)?,
    );
    Some(world)
}

fn maze_world(special: &Special) -> Option<DenseWorld> {
    let mut world = floor_world(special)?;
    for wall in MAZE_WALLS {
        world.fill(
            BlockPos::new(wall.x, 1, -LAYOUT_EXTENT),
            BlockPos::new(wall.x, 3, LAYOUT_EXTENT),
            special.id(PathType::Blocked)?,
        );
        world.fill(
            BlockPos::new(wall.x, 1, wall.gap_z),
            BlockPos::new(wall.x, 3, wall.gap_z),
            BlockStateId::AIR,
        );
    }
    Some(world)
}

fn hills_world(special: &Special) -> Option<DenseWorld> {
    let mut world = DenseWorld::new(3);
    for x in -LAYOUT_EXTENT..=LAYOUT_EXTENT {
        for z in -LAYOUT_EXTENT..=LAYOUT_EXTENT {
            let profile_index = x.div_euclid(2).rem_euclid(4) as usize;
            let height = HILL_PROFILE.get(profile_index).copied().unwrap_or(0)
                + z.div_euclid(3).rem_euclid(2);
            world.fill(
                BlockPos::new(x, 0, z),
                BlockPos::new(x, height, z),
                special.id(PathType::Blocked)?,
            );
        }
    }
    Some(world)
}

fn danger_world(special: &Special, last_local_x: i32, last_local_z: i32) -> Option<DenseWorld> {
    let mut world = floor_world(special)?;
    for x in -LAYOUT_EXTENT..=LAYOUT_EXTENT {
        for z in -LAYOUT_EXTENT..=LAYOUT_EXTENT {
            let local_x = x.rem_euclid(10);
            let local_z = z.rem_euclid(10);
            if !(3..=last_local_x).contains(&local_x) || !(2..=last_local_z).contains(&local_z) {
                continue;
            }
            let (height, kind) = match (x.div_euclid(10) + z.div_euclid(10)).rem_euclid(4) {
                0 => (0, PathType::Fire),
                1 => (1, PathType::Damaging),
                2 => (0, PathType::Water),
                _ => (0, PathType::Lava),
            };
            world.set(BlockPos::new(x, height, z), special.id(kind)?);
        }
    }
    Some(world)
}

fn shore_world(special: &Special) -> Option<DenseWorld> {
    let mut world = floor_world(special)?;
    world.fill(
        BlockPos::new(-LAYOUT_EXTENT, 1, -LAYOUT_EXTENT),
        BlockPos::new(2, 1, LAYOUT_EXTENT),
        special.id(PathType::Blocked)?,
    );
    world.fill(
        BlockPos::new(3, 1, -LAYOUT_EXTENT),
        BlockPos::new(LAYOUT_EXTENT, 1, LAYOUT_EXTENT),
        special.id(PathType::Water)?,
    );
    Some(world)
}

fn scenarios() -> [Scenario; 8] {
    let unreachable = BlockPos::new(0, 65, 0);
    [
        Scenario {
            name: "dense_floor_560",
            world: floor_world,
            start_y: 1.0,
            width: 0.6,
            height: 1.95,
            target: unreachable,
            budget: 561,
            expected_pops: 560,
            expected_status: PathStatus::SearchLimit,
        },
        Scenario {
            name: "dense_floor_1508",
            world: floor_world,
            start_y: 1.0,
            width: 0.6,
            height: 1.95,
            target: unreachable,
            budget: 1509,
            expected_pops: 1508,
            expected_status: PathStatus::SearchLimit,
        },
        Scenario {
            name: "dense_maze",
            world: maze_world,
            start_y: 1.0,
            width: 0.6,
            height: 1.95,
            target: BlockPos::new(18, 1, 0),
            budget: 1509,
            expected_pops: 229,
            expected_status: PathStatus::Reached,
        },
        Scenario {
            name: "dense_hills",
            world: hills_world,
            start_y: 1.0,
            width: 0.6,
            height: 1.95,
            target: unreachable,
            budget: 561,
            expected_pops: 560,
            expected_status: PathStatus::SearchLimit,
        },
        Scenario {
            name: "dense_danger_10",
            world: |special| danger_world(special, 4, 6),
            start_y: 1.0,
            width: 0.6,
            height: 1.95,
            target: unreachable,
            budget: 1509,
            expected_pops: 1508,
            expected_status: PathStatus::SearchLimit,
        },
        Scenario {
            name: "dense_danger_30",
            world: |special| danger_world(special, 7, 7),
            start_y: 1.0,
            width: 0.6,
            height: 1.95,
            target: unreachable,
            budget: 1509,
            expected_pops: 1508,
            expected_status: PathStatus::SearchLimit,
        },
        Scenario {
            name: "dense_shore",
            world: shore_world,
            start_y: 2.0,
            width: 0.6,
            height: 1.95,
            target: unreachable,
            budget: 561,
            expected_pops: 560,
            expected_status: PathStatus::SearchLimit,
        },
        Scenario {
            name: "dense_wide_floor_560",
            world: floor_world,
            start_y: 1.0,
            width: 1.4,
            height: 0.9,
            target: unreachable,
            budget: 561,
            expected_pops: 560,
            expected_status: PathStatus::SearchLimit,
        },
    ]
}

fn bench_search_matrix(criterion: &mut Criterion) -> Option<()> {
    let special = Special::new()?;
    for scenario in scenarios() {
        let mut world = (scenario.world)(&special)?;
        world.build_masks(&special.tables.collision);
        let limits = SearchLimits {
            length: 64.0,
            budget: scenario.budget,
        };
        let position = DVec3::new(0.5, scenario.start_y, 0.5);
        let mut inputs = MobInputs::new(
            TestFixture::query_entity(position),
            Aabb::of_body(position, scenario.width, scenario.height),
            scenario.width,
            scenario.height,
        );
        inputs.on_ground = true;
        inputs.path.malus = MalusTable::new([(PathType::Lava, 8.0)]);
        let region = SearchRegion::new(inputs.path.block_position, limits.length, -64..=319);
        let mut scratch = SearchScratch::default();
        let mut path = Path::default();
        let mut run = || {
            let mut evaluator = GroundEvaluator::new(
                &world,
                &special.tables,
                &special.types,
                &inputs,
                &region,
                &mut scratch,
            )?;
            let mut search = PathSearch::new(&mut evaluator, &[scenario.target], 0, limits)?;
            search.advance(usize::MAX);
            let status = search.write_path(&mut path)?.status;
            black_box(&path);
            Some((search.popped(), status))
        };
        assert_eq!(
            run(),
            Some((scenario.expected_pops, scenario.expected_status)),
            "the scenario {} must produce a search and a path with the named pops and status",
            scenario.name
        );
        eprintln!(
            "{}: {} pops, {:?}",
            scenario.name, scenario.expected_pops, scenario.expected_status
        );
        criterion.bench_function(scenario.name, |bench| bench.iter(&mut run));
    }
    Some(())
}

fn main() -> Result<(), &'static str> {
    let mut criterion = Criterion::default().configure_from_args();
    bench_search_matrix(&mut criterion).ok_or("every benchmark scenario must build its world")?;
    criterion.final_summary();
    Ok(())
}
