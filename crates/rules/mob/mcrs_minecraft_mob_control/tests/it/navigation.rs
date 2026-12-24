use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_control::ControlInput;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::SearchRequest;
use mcrs_minecraft_mob_view::PathIntent;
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
    input: ControlInput,
}

impl Rig {
    fn new() -> Self {
        Self {
            navigation: Navigation::default(),
            input: fixture::input(DVec3::new(0.5, 0.0, 0.5)),
        }
    }

    fn order(&mut self, target: PathTarget, reach: u32) {
        self.navigation.apply(
            &PathIntent::Navigate(PathOrder {
                target,
                reach,
                speed_modifier: 1.0,
            }),
            self.input.tick,
        );
    }

    fn compare(&mut self, target: BlockPos) -> Option<SearchRequest> {
        let tick = self.input.tick;
        self.navigation.target_to_compare(tick)?;
        self.navigation.compare(Some(target), tick)
    }

    fn accept(&mut self, found: Option<&mut Path>) {
        self.navigation
            .accept(found, &self.input, |_| false, |_| false);
    }

    fn step(&mut self) {
        self.navigation.step(&self.input, |_| false, |_| None);
        self.input.tick += 1;
    }

    fn walk_to_the_end(&mut self) {
        while let Some(node) = self
            .navigation
            .path()
            .and_then(|path| path.nodes.get(path.next))
        {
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
        (PathStatus::Partial, Progress::Unreachable),
    ] {
        for target in [PathTarget::Block(BlockPos::new(5, 0, 0)), QUARRY] {
            let mut rig = Rig::new();
            assert_eq!(rig.navigation.progress(), Progress::Idle);
            rig.order(target, 0);
            assert!(rig.compare(BlockPos::new(5, 0, 0)).is_some());
            let mut found = line(5);
            found.status = status;
            rig.accept(Some(&mut found));
            assert_eq!(rig.navigation.progress(), Progress::Running);
            rig.walk_to_the_end();
            assert_eq!(rig.compare(BlockPos::new(5, 0, 0)), None);
            assert_eq!(rig.navigation.progress(), progress, "{target:?} {status:?}");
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
    let before = rig.navigation.clone();
    rig.input.tick = 7;
    rig.order(first, 0);
    assert_eq!(
        rig.navigation, before,
        "the same order makes no request and keeps the path"
    );
    rig.order(PathTarget::Block(BlockPos::new(0, 0, 5)), 0);
    assert_eq!(
        rig.navigation.path(),
        Some(&line(5)),
        "the mob keeps its path until the search of the new order runs"
    );
    assert_eq!(
        rig.compare(BlockPos::new(0, 0, 5)),
        Some(SearchRequest {
            target: BlockPos::new(0, 0, 5),
            reach: 0,
            since: 7
        })
    );
    rig.navigation.apply(&PathIntent::Clear, rig.input.tick);
    assert_eq!(rig.navigation.progress(), Progress::Idle);
    assert_eq!(rig.navigation.path(), None);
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
    assert_eq!(rig.navigation.progress(), Progress::Running);
    assert!(rig.compare(BlockPos::new(6, 0, 0)).is_some());
    rig.accept(Some(&mut with_reach(line(6), 1)));
    rig.walk_to_the_end();
    assert_eq!(rig.compare(BlockPos::new(6, 0, 1)), None);
    assert_eq!(rig.navigation.progress(), Progress::Arrived);
}

#[test]
fn ord_004_the_same_nodes_take_the_status_of_the_last_search() {
    let mut rig = Rig::new();
    rig.order(QUARRY, 0);
    rig.compare(BlockPos::new(5, 0, 9));
    let mut found = line(5);
    found.status = PathStatus::Partial;
    found.target = BlockPos::new(5, 0, 9);
    rig.accept(Some(&mut found));
    rig.input.tick = 10;
    assert!(rig.compare(BlockPos::new(5, 0, 0)).is_some());
    rig.accept(Some(&mut line(5)));
    rig.walk_to_the_end();
    assert_eq!(rig.compare(BlockPos::new(5, 0, 0)), None);
    assert_eq!(rig.navigation.progress(), Progress::Arrived);
}

#[test]
fn ord_005_a_request_without_a_path_ends_the_order_unless_an_entity_order_still_walks() {
    for (target, walks, progress) in [
        (QUARRY, true, Progress::Running),
        (QUARRY, false, Progress::Unreachable),
        (
            PathTarget::Block(BlockPos::new(9, 0, 0)),
            true,
            Progress::Unreachable,
        ),
    ] {
        let mut rig = Rig::new();
        if walks {
            rig.order(PathTarget::Block(BlockPos::new(5, 0, 0)), 0);
            rig.compare(BlockPos::new(5, 0, 0));
            rig.accept(Some(&mut line(5)));
        }
        rig.order(target, 0);
        assert!(rig.compare(BlockPos::new(9, 0, 0)).is_some());
        rig.accept(None);
        assert_eq!(rig.navigation.progress(), progress, "{target:?} {walks}");
        assert_eq!(
            rig.navigation.path().is_some(),
            progress == Progress::Running
        );
    }
    let mut rig = Rig::new();
    rig.order(QUARRY, 0);
    assert_eq!(rig.navigation.compare(None, 0), None);
    assert_eq!(
        rig.navigation.progress(),
        Progress::Unreachable,
        "the entity is gone"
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
        rig.navigation
            .notice_changes(rig.input.position, &[at], rig.input.tick);
        assert_eq!(
            rig.compare(BlockPos::new(20, 0, 0)).is_some(),
            near,
            "{at:?}"
        );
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
    rig.navigation
        .notice_changes(rig.input.position, &change, 30);
    assert!(rig.compare(target).is_some());
    rig.accept(Some(&mut line(20)));
    for tick in 31..=50 {
        rig.input.tick = tick;
        rig.navigation
            .notice_changes(rig.input.position, &change, tick);
        assert_eq!(rig.compare(target), None, "tick {tick}");
    }
    rig.input.tick = 51;
    assert_eq!(
        rig.compare(target).map(|request| request.since),
        Some(31),
        "the recompute waits since the first change"
    );
    rig.walk_to_the_end();
    assert_eq!(rig.navigation.progress(), Progress::Arrived);
    assert_eq!(rig.navigation.target_to_compare(200), None);
}
