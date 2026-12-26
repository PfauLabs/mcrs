use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_control::ControlInput;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_mob_control::SearchRequest;
use mcrs_minecraft_mob_control::ShapeChanges;
use mcrs_minecraft_mob_view::OrderId;
use mcrs_minecraft_mob_view::PathFailure;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_path::Path;
use mcrs_minecraft_path::PathStatus;
use mcrs_voxel::BlockPos;

use super::fixture;
use super::fixture::path;

const QUARRY: PathTarget = PathTarget::Entity(EntityUuid::from_u128(7));

struct Rig {
    navigation: Navigation,
    walk: PathWalk,
    last: Option<OrderId>,
    input: ControlInput,
}

impl Rig {
    fn new() -> Self {
        Self {
            navigation: Navigation::default(),
            walk: PathWalk::default(),
            last: None,
            input: fixture::input(DVec3::new(0.5, 0.0, 0.5)),
        }
    }

    fn order(&mut self, target: PathTarget, reach: u32) {
        let mut order = PathOrder::to(target);
        order.reach = reach;
        self.go(order);
    }

    fn go(&mut self, order: PathOrder) {
        self.last = Some(self.navigation.go(order));
    }

    fn progress(&self) -> Progress {
        self.last
            .map_or(Progress::Idle, |id| self.navigation.progress(id))
    }

    fn begin_tick(&mut self, changed: &[BlockPos], tick: u64) {
        let mut changes = ShapeChanges::default();
        changes.add(changed.iter().copied());
        self.walk
            .begin_tick(&mut self.navigation, self.input.position, &changes, tick);
    }

    fn compare(&mut self, target: BlockPos) -> Option<SearchRequest> {
        let tick = self.input.tick;
        self.begin_tick(&[], tick);
        self.walk.target_to_compare(&self.navigation, tick)?;
        self.walk.compare(&mut self.navigation, Ok(target), tick)
    }

    fn accept(&mut self, found: Option<&mut Path>) {
        self.walk.accept(
            &mut self.navigation,
            found,
            &self.input,
            |_| false,
            |_| false,
        );
    }

    fn step(&mut self) {
        self.walk
            .step(&mut self.navigation, &self.input, |_| false, |_| None);
        self.input.tick += 1;
    }

    fn walk_to_the_end(&mut self) {
        while let Some(node) = self.walk.path().and_then(|path| path.nodes.get(path.next)) {
            self.input.position = node.position.bottom_centre();
            self.step();
        }
    }
}

fn line(length: i32) -> Path {
    path((0..=length).map(|x| BlockPos::new(x, 0, 0)))
}

#[test]
fn ord_002_the_end_of_a_path_gives_the_progress_of_its_status() {
    for (status, progress) in [
        (PathStatus::Reached, Progress::Arrived),
        (PathStatus::NoWay, Progress::Unreachable(PathFailure::NoWay)),
        (
            PathStatus::SearchLimit,
            Progress::Unreachable(PathFailure::SearchLimit),
        ),
    ] {
        for target in [PathTarget::Block(BlockPos::new(5, 0, 0)), QUARRY] {
            let mut rig = Rig::new();
            assert_eq!(rig.progress(), Progress::Idle);
            rig.order(target, 0);
            assert!(rig.compare(BlockPos::new(5, 0, 0)).is_some());
            let mut found = line(5);
            found.status = status;
            rig.accept(Some(&mut found));
            assert_eq!(rig.progress(), Progress::Running);
            rig.walk_to_the_end();
            assert_eq!(rig.compare(BlockPos::new(5, 0, 0)), None);
            assert_eq!(rig.progress(), progress, "{target:?} {status:?}");
        }
    }
}

#[test]
fn ord_001_an_order_is_replaced_repeated_or_cleared() {
    let first = PathTarget::Block(BlockPos::new(5, 0, 0));
    let mut rig = Rig::new();
    rig.order(first, 0);
    rig.compare(BlockPos::new(5, 0, 0));
    rig.accept(Some(&mut line(5)));
    let before = rig.walk.clone();
    rig.input.tick = 7;
    rig.order(first, 0);
    rig.begin_tick(&[], 7);
    assert_eq!(
        rig.walk, before,
        "the same order makes no request and keeps the path"
    );
    rig.order(PathTarget::Block(BlockPos::new(0, 0, 5)), 0);
    assert_eq!(
        rig.walk.path(),
        Some(&line(5)),
        "the mob keeps its path until the search of the new order runs"
    );
    assert_eq!(
        rig.compare(BlockPos::new(0, 0, 5)),
        Some(SearchRequest {
            target: BlockPos::new(0, 0, 5),
            since: 7
        })
    );
    rig.navigation.stop();
    assert_eq!(rig.progress(), Progress::Dropped);
    rig.begin_tick(&[], 7);
    assert_eq!(rig.walk.path(), None);
}

#[test]
fn ord_006_an_order_that_changes_while_it_waits_keeps_its_place() {
    let mut rig = Rig::new();
    for tick in 3..6 {
        rig.input.tick = tick;
        rig.order(PathTarget::Block(BlockPos::new(tick as i32, 0, 0)), 0);
        let request = rig.compare(BlockPos::new(tick as i32, 0, 0));
        assert_eq!(request.map(|request| request.since), Some(3));
    }
}

#[test]
fn ord_004_an_entity_that_moves_out_of_reach_gets_a_new_search_after_ten_ticks() {
    struct Case {
        moved: BlockPos,
        searches: bool,
    }
    for case in [
        Case {
            moved: BlockPos::new(20, 0, 0),
            searches: false,
        },
        Case {
            moved: BlockPos::new(20, 0, 2),
            searches: false,
        },
        Case {
            moved: BlockPos::new(20, 0, 3),
            searches: true,
        },
    ] {
        let mut rig = Rig::new();
        rig.order(QUARRY, 2);
        rig.compare(BlockPos::new(20, 0, 0));
        rig.accept(Some(&mut with_reach(line(20), 2)));
        for tick in 1..10 {
            rig.input.tick = tick;
            assert_eq!(rig.compare(case.moved), None, "tick {tick}");
        }
        rig.input.tick = 10;
        assert_eq!(rig.compare(case.moved).is_some(), case.searches);
    }
}

fn with_reach(mut path: Path, reach: u32) -> Path {
    path.reach = reach;
    path
}

#[test]
fn ord_004_a_done_path_that_leads_nowhere_near_the_entity_is_searched_again_at_once() {
    let mut rig = Rig::new();
    rig.order(QUARRY, 1);
    rig.compare(BlockPos::new(2, 0, 0));
    rig.accept(Some(&mut with_reach(line(2), 1)));
    rig.walk_to_the_end();
    assert_eq!(rig.progress(), Progress::Running);
    assert!(rig.compare(BlockPos::new(6, 0, 0)).is_some());
    rig.accept(Some(&mut with_reach(line(6), 1)));
    rig.walk_to_the_end();
    assert_eq!(rig.compare(BlockPos::new(6, 0, 1)), None);
    assert_eq!(rig.progress(), Progress::Arrived);
}

#[test]
fn ord_004_the_same_nodes_take_the_status_of_the_last_search() {
    let mut rig = Rig::new();
    rig.order(QUARRY, 0);
    rig.compare(BlockPos::new(5, 0, 9));
    let mut found = line(5);
    found.status = PathStatus::NoWay;
    found.target = BlockPos::new(5, 0, 9);
    rig.accept(Some(&mut found));
    rig.input.tick = 10;
    assert!(rig.compare(BlockPos::new(5, 0, 0)).is_some());
    rig.accept(Some(&mut line(5)));
    rig.walk_to_the_end();
    assert_eq!(rig.compare(BlockPos::new(5, 0, 0)), None);
    assert_eq!(rig.progress(), Progress::Arrived);
}

#[test]
fn ord_005_a_request_without_a_path_ends_the_order_unless_an_entity_order_still_walks() {
    for (target, walks, progress) in [
        (QUARRY, true, Progress::Running),
        (QUARRY, false, Progress::Unreachable(PathFailure::NoWay)),
        (
            PathTarget::Block(BlockPos::new(9, 0, 0)),
            true,
            Progress::Unreachable(PathFailure::NoWay),
        ),
    ] {
        let mut rig = Rig::new();
        if walks {
            rig.order(PathTarget::Block(BlockPos::new(5, 0, 0)), 0);
            rig.compare(BlockPos::new(5, 0, 0));
            rig.accept(Some(&mut line(5)));
        }
        let mut order = PathOrder::to(target);
        order.reach = 0;
        order.speed_modifier = 2.0;
        rig.go(order);
        assert!(rig.compare(BlockPos::new(9, 0, 0)).is_some());
        rig.accept(None);
        assert_eq!(rig.progress(), progress, "{target:?} {walks}");
        let kept = line(5);
        assert_eq!(
            rig.walk.path(),
            (progress == Progress::Running).then_some(&kept)
        );
        if progress == Progress::Running {
            let followed = rig
                .walk
                .step(&mut rig.navigation, &rig.input, |_| false, |_| None);
            assert_eq!(
                followed.wanted.map(|wanted| wanted.speed_modifier),
                Some(1.0),
                "a search without a path keeps the speed of the path"
            );
        }
    }
    let mut rig = Rig::new();
    rig.order(QUARRY, 0);
    rig.begin_tick(&[], 0);
    assert_eq!(
        rig.walk
            .compare(&mut rig.navigation, Err(PathFailure::TargetGone), 0),
        None
    );
    assert_eq!(
        rig.progress(),
        Progress::Unreachable(PathFailure::TargetGone)
    );
}

#[test]
fn rcp_001_a_block_near_the_rest_of_the_path_triggers_a_recompute() {
    for (at, near) in [
        (BlockPos::new(10, 0, 0), true),
        (BlockPos::new(-11, 0, 0), true),
        (BlockPos::new(-12, 0, 0), false),
        (BlockPos::new(5, 21, 0), false),
    ] {
        let mut rig = Rig::new();
        rig.order(PathTarget::Block(BlockPos::new(20, 0, 0)), 0);
        rig.compare(BlockPos::new(20, 0, 0));
        rig.accept(Some(&mut line(20)));
        rig.input.tick = 21;
        rig.begin_tick(&[at], rig.input.tick);
        assert_eq!(
            rig.compare(BlockPos::new(20, 0, 0)).is_some(),
            near,
            "{at:?}"
        );
    }
}

#[test]
fn rcp_001_the_changes_near_a_point_are_those_of_a_test_of_each_change() {
    let mut changed: Vec<BlockPos> = (-6..=6)
        .rev()
        .flat_map(|x| [(3, 0), (0, 4), (0, 0)].map(|(y, z)| BlockPos::new(x, y, z)))
        .collect();
    changed.push(BlockPos::new(0, 0, 0));
    for changed in [
        &[],
        &changed[..],
        &changed[..3],
        &changed[changed.len() - 4..],
    ] {
        let mut changes = ShapeChanges::default();
        changes.add(changed.iter().copied());
        for x in [-9.5, -7.5, -5.5, -1.0, 0.5, 1.25, 5.5, 8.5, 11.5] {
            for distance in [0.0, 1.0, 3.0, 5.0, 5.5] {
                let point = DVec3::new(x, 0.5, 0.5);
                let near = |at: &BlockPos| {
                    let centre = at.as_dvec3() + DVec3::splat(0.5);
                    centre.distance_squared(point) < distance * distance
                };
                assert_eq!(
                    changes.any_within(distance, point),
                    changed.iter().any(near),
                    "{} changes, x {x}, distance {distance}",
                    changed.len()
                );
            }
        }
    }
}

#[test]
fn rcp_002_a_recompute_waits_until_20_ticks_after_the_last_one_and_ends_with_the_path() {
    let mut rig = Rig::new();
    let target = BlockPos::new(20, 0, 0);
    rig.order(PathTarget::Block(target), 0);
    rig.compare(target);
    rig.accept(Some(&mut line(20)));
    let change = [BlockPos::new(10, 0, 0)];
    rig.input.tick = 30;
    rig.begin_tick(&change, 30);
    assert!(rig.compare(target).is_some());
    rig.accept(Some(&mut line(20)));
    for tick in 31..=50 {
        rig.input.tick = tick;
        rig.begin_tick(&change, tick);
        assert_eq!(rig.compare(target), None, "tick {tick}");
    }
    rig.input.tick = 51;
    assert_eq!(rig.compare(target).map(|request| request.since), Some(51));
    rig.walk_to_the_end();
    assert_eq!(rig.progress(), Progress::Arrived);
    assert_eq!(rig.walk.target_to_compare(&rig.navigation, 200), None);
}

#[test]
fn ord_003_a_new_order_reuses_only_a_reached_path_of_no_larger_reach() {
    let target = BlockPos::new(20, 0, 0);
    for (status, reach, searches) in [
        (PathStatus::Reached, 3, false),
        (PathStatus::Reached, 2, true),
        (PathStatus::SearchLimit, 4, true),
    ] {
        for order in [PathTarget::Block(target), QUARRY] {
            let mut rig = Rig::new();
            rig.order(QUARRY, 3);
            rig.compare(target);
            let mut found = with_reach(line(20), 3);
            found.status = status;
            rig.accept(Some(&mut found));
            let mut order = PathOrder::to(order);
            order.reach = reach;
            order.length = Some(32);
            rig.go(order);
            assert_eq!(
                rig.compare(target).is_some(),
                searches,
                "{order:?} {status:?} {reach}"
            );
        }
    }
}

#[test]
fn ord_004_a_path_with_the_reach_of_an_older_order_does_not_end_the_new_one() {
    let mut rig = Rig::new();
    rig.order(QUARRY, 8);
    rig.compare(BlockPos::new(9, 0, 0));
    let mut found = with_reach(line(2), 8);
    found.target = BlockPos::new(9, 0, 0);
    rig.accept(Some(&mut found));
    rig.order(QUARRY, 1);
    assert!(rig.compare(BlockPos::new(9, 0, 0)).is_some());
    rig.accept(None);
    rig.walk_to_the_end();
    assert!(rig.compare(BlockPos::new(9, 0, 0)).is_some());
    assert_eq!(rig.progress(), Progress::Running);
}

#[test]
fn ord_004_a_partial_path_to_a_target_that_moves_searches_once_in_ten_ticks_and_ends_stuck() {
    let mut rig = Rig::new();
    rig.order(QUARRY, 1);
    let mut searches = Vec::new();
    while rig.progress() == Progress::Running {
        let tick = rig.input.tick;
        let target = BlockPos::new(50, 0, tick as i32);
        if rig.compare(target).is_some() {
            searches.push(tick);
            let mut found = line(0);
            found.status = PathStatus::NoWay;
            found.target = target;
            rig.accept(Some(&mut found));
        }
        rig.step();
    }
    assert_eq!(searches, (0..=100).step_by(10).collect::<Vec<_>>());
    assert_eq!(rig.progress(), Progress::Stuck);
}

fn chase_without_moving(movement_speed: f64, ticks: u64) -> Option<u64> {
    let mut rig = Rig::new();
    rig.input.speed = movement_speed as f32;
    rig.input.movement_speed = movement_speed;
    rig.order(QUARRY, 1);
    (0..ticks).find(|tick| {
        let target = BlockPos::new(20, 0, (tick / 20 % 8 * 3) as i32);
        if rig.compare(target).is_some() {
            let mut found = path((0..=20).map(|x| BlockPos::new(x, 0, 0)).chain([target]));
            rig.accept(Some(&mut found));
        }
        rig.step();
        rig.progress() == Progress::Stuck
    })
}

#[test]
fn ord_007_a_mob_that_does_not_move_is_stuck_after_101_ticks_although_its_path_changes() {
    assert_eq!(chase_without_moving(0.25, 1000), Some(100));
    assert_eq!(
        chase_without_moving(0.0, 1000),
        None,
        "a mob that cannot move keeps its order"
    );
}

#[test]
fn ord_007_the_window_starts_again_when_the_mob_moves_and_stops_while_a_request_waits() {
    let mut rig = Rig::new();
    rig.order(PathTarget::Block(BlockPos::new(90, 0, 0)), 0);
    for _ in 0..300 {
        rig.step();
    }
    assert_eq!(rig.progress(), Progress::Running);
    rig.compare(BlockPos::new(90, 0, 0));
    rig.accept(Some(&mut line(90)));
    for tick in 0..400 {
        rig.input.position.x += 0.02;
        rig.step();
        assert_eq!(rig.progress(), Progress::Running, "tick {tick}");
    }
}

#[test]
fn ord_008_a_mob_more_than_a_block_from_its_leg_drops_its_path_and_searches_at_once() {
    for (moved, leaves) in [
        (DVec3::new(0.0, 0.0, 1.0), false),
        (DVec3::new(0.0, 0.0, 1.01), true),
        (DVec3::new(-1.0, 0.0, 0.0), false),
        (DVec3::new(-1.01, 0.0, 0.0), true),
        (DVec3::new(0.0, 1.0, 0.0), false),
        (DVec3::new(0.0, 1.01, 0.0), true),
        (DVec3::new(0.0, -1.0, 0.0), false),
        (DVec3::new(0.0, -1.01, 0.0), true),
    ] {
        let target = BlockPos::new(5, 0, 0);
        let mut rig = Rig::new();
        rig.order(PathTarget::Block(target), 0);
        rig.compare(target);
        rig.accept(Some(&mut line(5)));
        rig.step();
        rig.input.position += moved;
        rig.walk
            .notice_position(&rig.navigation, rig.input.position, 0.6, rig.input.tick);
        assert_eq!(rig.walk.path().is_none(), leaves, "{moved}");
        assert_eq!(rig.compare(target).is_some(), leaves, "{moved}");
        assert_eq!(rig.progress(), Progress::Running);
    }
}

#[test]
fn ord_004_a_recompute_that_waits_does_not_stop_the_comparison_with_the_entity() {
    let mut rig = Rig::new();
    let change = [BlockPos::new(10, 0, 0)];
    rig.order(QUARRY, 1);
    rig.compare(BlockPos::new(20, 0, 0));
    rig.accept(Some(&mut with_reach(line(20), 1)));
    rig.input.tick = 30;
    rig.begin_tick(&change, 30);
    assert!(rig.compare(BlockPos::new(20, 0, 0)).is_some());
    rig.accept(Some(&mut with_reach(line(20), 1)));
    let searched = (31..=60).find(|&tick| {
        rig.input.tick = tick;
        rig.begin_tick(&change, tick);
        rig.compare(BlockPos::new(20, 0, 9)).is_some()
    });
    assert_eq!(searched, Some(40));
}

#[test]
fn ord_007_blocks_that_change_near_the_path_do_not_stretch_the_window() {
    let mut rig = Rig::new();
    let target = BlockPos::new(20, 0, 0);
    let change = [BlockPos::new(10, 0, 0)];
    rig.order(PathTarget::Block(target), 0);
    rig.compare(target);
    rig.accept(Some(&mut line(20)));
    let stuck = (0..1000).find(|&side| {
        let tick = rig.input.tick;
        rig.begin_tick(&change, tick);
        if rig.compare(target).is_some() {
            let turn = BlockPos::new(20, 0, side % 2);
            let nodes = (0..20)
                .map(|x| BlockPos::new(x, 0, 0))
                .chain([turn, target]);
            rig.accept(Some(&mut path(nodes)));
        }
        rig.step();
        rig.progress() == Progress::Stuck
    });
    assert_eq!(stuck, Some(100));
}

#[test]
fn ord_009_the_orders_that_lose_a_tick_leave_no_trace_in_the_order_that_holds() {
    struct Case {
        loser: fn(&mut Navigation),
        status: PathStatus,
        searches: usize,
    }
    for case in [
        Case {
            loser: |_| {},
            status: PathStatus::Reached,
            searches: 1,
        },
        Case {
            loser: |navigation| {
                let other = PathTarget::Block(BlockPos::new(0, 0, 9));
                navigation.go(PathOrder::to(other));
            },
            status: PathStatus::Reached,
            searches: 1,
        },
        Case {
            loser: |navigation| {
                let other = PathTarget::Block(BlockPos::new(0, 0, 9));
                navigation.go(PathOrder::to(other));
            },
            status: PathStatus::SearchLimit,
            searches: 1,
        },
        Case {
            loser: Navigation::stop,
            status: PathStatus::Reached,
            searches: 1,
        },
    ] {
        let target = BlockPos::new(20, 0, 0);
        let mut rig = Rig::new();
        let mut searches = 0;
        let stuck = (0..300).find(|_| {
            (case.loser)(&mut rig.navigation);
            rig.order(PathTarget::Block(target), 1);
            assert_eq!(rig.progress(), Progress::Running);
            if rig.compare(target).is_some() {
                searches += 1;
                let mut found = with_reach(line(20), 1);
                found.status = case.status;
                rig.accept(Some(&mut found));
            }
            rig.step();
            rig.progress() == Progress::Stuck
        });
        assert_eq!((stuck, searches), (Some(100), case.searches));
    }
}

#[test]
fn ord_001_the_last_word_of_a_tick_is_heard_at_once() {
    let order = PathOrder::to(PathTarget::Block(BlockPos::new(5, 0, 0)));
    let mut rig = Rig::new();
    rig.go(order);
    let held = rig.navigation.order().map(|(_, order)| order);
    assert_eq!(held, Some(&order));
    rig.compare(BlockPos::new(5, 0, 0));
    rig.accept(Some(&mut line(5)));
    rig.navigation.stop();
    assert_eq!(rig.progress(), Progress::Dropped);
    rig.begin_tick(&[], 0);
    assert_eq!((rig.navigation.order(), rig.walk.path()), (None, None));
}

#[test]
fn ord_006_a_recompute_waits_for_its_place_only_after_its_pause() {
    let mut rig = Rig::new();
    let target = BlockPos::new(20, 0, 0);
    let change = [BlockPos::new(10, 0, 0)];
    rig.order(PathTarget::Block(target), 0);
    rig.compare(target);
    rig.accept(Some(&mut line(20)));
    rig.input.tick = 30;
    rig.begin_tick(&change, 30);
    assert!(rig.compare(target).is_some());
    rig.accept(Some(&mut line(20)));
    rig.input.tick = 31;
    rig.begin_tick(&change, 31);
    rig.input.tick = 45;
    let next = BlockPos::new(0, 0, 20);
    rig.order(PathTarget::Block(next), 0);
    assert_eq!(rig.compare(next).map(|request| request.since), Some(45));
}

#[test]
fn ord_001_a_repeated_order_with_a_speed_that_is_no_number_makes_no_request() {
    let target = BlockPos::new(5, 0, 0);
    let mut order = PathOrder::to(PathTarget::Block(target));
    order.speed_modifier = f32::NAN;
    let mut rig = Rig::new();
    rig.go(order);
    rig.compare(target);
    let mut found = with_reach(line(5), 1);
    found.status = PathStatus::SearchLimit;
    rig.accept(Some(&mut found));
    rig.go(order);
    assert_eq!(rig.compare(target), None);
}

#[test]
fn rcp_002_an_order_that_reuses_the_path_leaves_the_recompute_to_search() {
    let target = BlockPos::new(20, 0, 0);
    let change = [BlockPos::new(10, 0, 0)];
    for order_tick in [45, 31] {
        let mut rig = Rig::new();
        rig.order(PathTarget::Block(target), 0);
        rig.compare(target);
        rig.accept(Some(&mut line(20)));
        rig.input.tick = 30;
        rig.begin_tick(&change, 30);
        assert!(rig.compare(target).is_some());
        rig.accept(Some(&mut line(20)));
        let searched = (31..=60).find(|&tick| {
            rig.input.tick = tick;
            if tick == order_tick {
                let mut order = PathOrder::to(PathTarget::Block(target));
                order.length = Some(32);
                rig.go(order);
            }
            let changed: &[BlockPos] = if tick == 31 { &change } else { &[] };
            rig.begin_tick(changed, tick);
            rig.compare(target).is_some()
        });
        assert_eq!(searched, Some(51), "order at tick {order_tick}");
    }
}
