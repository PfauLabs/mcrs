use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_physics_fixtures::Errands;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::PathFailure;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

const ARRIVED: [Progress; 3] = [Progress::Idle, Progress::Running, Progress::Arrived];
const NO_WAY: [Progress; 3] = [
    Progress::Idle,
    Progress::Running,
    Progress::Unreachable(PathFailure::NoWay),
];

#[test]
fn ord_002_a_pig_walks_around_a_wall_and_arrives() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    errands.fill([4, 0, -2], [4, 1, 2], stone).unwrap();
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, Errands::to([7, 0, 0]), 0);
    let visited = errands.run_until_the_order_ends(pig, 400);
    assert_eq!(errands.heard(pig), ARRIVED);
    assert_eq!(visited.last(), Some(&Errands::block([7, 0, 0])));
    assert!(
        visited.iter().any(|at| at.x == 4 && at.z.abs() == 3),
        "the pig goes around the end of the wall: {visited:?}"
    );
}

#[test]
fn nod_006_a_pig_climbs_steps_of_one_block() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    errands.fill([3, 0, -20], [12, 0, 20], stone).unwrap();
    errands.fill([5, 1, -20], [12, 1, 20], stone).unwrap();
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, Errands::to([7, 2, 0]), 0);
    let visited = errands.run_until_the_order_ends(pig, 400);
    assert_eq!(errands.heard(pig), ARRIVED);
    assert_eq!(visited.last(), Some(&Errands::block([7, 2, 0])));
}

#[test]
fn nod_008_a_pig_drops_three_blocks_and_not_four() {
    for (height, heard) in [(3, ARRIVED), (4, NO_WAY)] {
        let mut errands = Errands::new(1);
        let stone = errands.blocks.stone;
        errands
            .fill([-1, 0, -1], [1, height - 1, 1], stone)
            .unwrap();
        let pig = errands.pig(1, [0, height, 0]);
        errands.order(pig, Errands::to([6, 0, 0]), 0);
        errands.run_until_the_order_ends(pig, 400);
        assert_eq!(errands.heard(pig), heard, "a pillar of {height} blocks");
    }
}

#[test]
fn nod_005_a_pig_crosses_a_ditch_of_water_on_the_dry_bridge() {
    let mut errands = Errands::new(1);
    let water = errands.blocks.water;
    errands.fill([3, -1, -14], [4, -1, 1], water).unwrap();
    errands.fill([3, -1, 5], [4, -1, 14], water).unwrap();
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, Errands::to([7, 0, 0]), 0);
    let visited = errands.run_until_the_order_ends(pig, 400);
    assert_eq!(errands.heard(pig), ARRIVED);
    assert!(
        visited.iter().all(|at| at.y == FLOOR),
        "no water: {visited:?}"
    );
    assert!(visited.contains(&Errands::block([3, 0, 3])), "{visited:?}");
}

#[test]
fn ord_002_a_pig_walks_up_to_an_enclosed_target_and_hears_that_it_is_unreachable() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    errands.fill([7, 0, -1], [9, 1, 1], stone).unwrap();
    errands
        .fill([8, 0, 0], [8, 1, 0], BlockStateId::AIR)
        .unwrap();
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, Errands::to([8, 0, 0]), 0);
    let visited = errands.run_until_the_order_ends(pig, 400);
    assert_eq!(
        errands.heard(pig).last(),
        Some(&Progress::Unreachable(PathFailure::SearchLimit))
    );
    let end = visited.last().copied().unwrap_or(Errands::block([0, 0, 0]));
    assert!(
        end.manhattan_distance(*Errands::block([8, 0, 0])) <= 3,
        "the pig walks to the end of the partial path: {visited:?}"
    );
}

#[test]
fn ord_005_a_missing_entity_and_an_unloaded_column_are_unreachable() {
    for (target, failure) in [
        (
            PathTarget::Entity(EntityUuid::from_u128(99)),
            PathFailure::TargetGone,
        ),
        (Errands::to([10_000, 0, 0]), PathFailure::ColumnNotLoaded),
    ] {
        let mut errands = Errands::new(1);
        let pig = errands.pig(1, [0, 0, 0]);
        errands.steps(4);
        errands.order(pig, target, 0);
        errands.steps(8);
        assert_eq!(
            errands.heard(pig),
            [Progress::Idle, Progress::Unreachable(failure)],
            "{target:?}"
        );
    }
}

#[test]
fn ord_003_an_order_in_the_air_waits_for_the_landing() {
    let mut errands = Errands::new(1);
    let pig = errands.pig(1, [0, 6, 0]);
    errands.order(pig, Errands::to([5, 0, 0]), 0);
    errands.run_until_the_order_ends(pig, 400);
    assert_eq!(errands.heard(pig), ARRIVED);
}

#[test]
fn ord_004_a_pig_follows_a_player_that_walks_behind_a_wall() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    errands.fill([4, 0, -3], [4, 1, 3], stone).unwrap();
    let pig = errands.pig(1, [0, 0, 0]);
    let player = errands.player([-6, 0, 0]);
    errands.order(pig, PathTarget::Entity(Errands::PLAYER), 1);
    for step in 0..60 {
        errands.step();
        let mut transform = errands
            .scene
            .app
            .world_mut()
            .get_mut::<Transform>(player)
            .expect("the player stays in the scene");
        if step < 48 {
            transform.translation.x += 0.25;
            transform.translation.z = -5.5;
        } else {
            transform.translation.z += 0.45;
        }
    }
    errands.run_until_the_order_ends(pig, 400);
    assert_eq!(errands.heard(pig), ARRIVED);
    let end = BlockPos::from(errands.position(pig).unwrap());
    assert!(
        end.manhattan_distance(*Errands::block([6, 0, -1])) <= 2,
        "{end:?}"
    );
}

#[test]
fn ord_004_a_pig_catches_a_pig_that_walks_away() {
    let mut errands = Errands::new(1);
    let hunter = errands.pig(1, [0, 0, 0]);
    let quarry = errands.pig(2, [3, 0, 0]);
    errands.order(quarry, Errands::to([3, 0, 12]), 0);
    errands.order(hunter, PathTarget::Entity(EntityUuid::from_u128(2)), 2);
    errands.run_until_the_order_ends(hunter, 400);
    assert_eq!(errands.heard(hunter), ARRIVED);
    assert!(
        errands
            .position(hunter)
            .unwrap()
            .distance(errands.position(quarry).unwrap())
            < 3.0
    );
}

#[test]
fn rcp_001_a_block_in_the_path_makes_the_pig_take_the_other_gap() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    errands.fill([4, 0, -9], [4, 1, 9], stone).unwrap();
    errands
        .fill([4, 0, 0], [4, 1, 0], BlockStateId::AIR)
        .unwrap();
    errands
        .fill([4, 0, 2], [4, 1, 2], BlockStateId::AIR)
        .unwrap();
    let pig = errands.pig(1, [0, 0, 0]);
    errands.steps(30);
    errands.order(pig, Errands::to([7, 0, 0]), 0);
    errands.steps(12);
    errands.fill([4, 0, 0], [4, 1, 0], stone).unwrap();
    let visited = errands.run_until_the_order_ends(pig, 400);
    assert_eq!(errands.heard(pig), ARRIVED);
    assert!(visited.contains(&Errands::block([4, 0, 2])), "{visited:?}");
}
