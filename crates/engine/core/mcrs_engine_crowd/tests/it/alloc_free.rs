use mcrs_engine_crowd::{Chooser, CrowdGrid, Limits, ShownSet, Viewpoint};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_test_alloc::{CountingAllocator, allocations};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

#[test]
fn a_warm_call_and_a_warm_move_allocate_nothing() {
    let limits = Limits {
        shown: 300,
        full_rate: 100,
    };
    check_a_warm_round(Some(limits), 64);
    check_a_warm_round(None, 24);
}

fn check_a_warm_round(limits: Option<Limits>, reach: u32) {
    let mut grid = CrowdGrid::default();
    let mut chooser = Chooser::default();
    let mut shown = ShownSet::default();
    for id in 0..2500 {
        let (x, z) = (id % 50, id / 50);
        grid.place(EntityId(id), [x as f64, 64.0, z as f64]);
    }
    let mut round = || {
        let mut turnover = 0;
        for x in [10.0, 40.0] {
            grid.place(EntityId(0), [x, 64.0, 25.0]);
            let viewpoint = Viewpoint {
                position: [x, 64.0, 25.0],
                own: Some(EntityId(0)),
                reach,
            };
            match limits {
                Some(limits) => chooser.choose(&grid, viewpoint, limits, 300, &mut shown),
                None => chooser.choose_all(&grid, viewpoint, &mut shown),
            }
            turnover += chooser.gained().len() + chooser.dropped().len();
        }
        turnover
    };
    round();
    round();

    let before = allocations();
    let turnover = round();
    let spent = allocations() - before;

    assert!(turnover > 0, "the warm round must gain and drop subjects");
    assert_eq!(spent, 0, "{limits:?}");
}
