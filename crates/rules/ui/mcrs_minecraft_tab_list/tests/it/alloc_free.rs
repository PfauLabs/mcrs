use mcrs_minecraft_tab_list::{
    TabContent, TabDiff, TabPatch, TabScratch, TabTable, TabViewer, Viewer,
};
use mcrs_test_alloc::{CountingAllocator, allocations};

use crate::spec::{Spec, Spot, player, rows};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

#[test]
fn a_list_without_a_change_allocates_nothing() {
    let spots = vec![Spot::text(5000), rows(0..1000), Spot::text(5001).only(1)];
    for spec in [Spec::Run(spots.clone()), Spec::Columns(vec![spots, vec![]])] {
        let mut content = TabContent::default();
        let mut scratch = TabScratch::default();
        let (mut table, mut diff) = (TabTable::default(), TabDiff::default());
        let (mut viewer, mut patch) = (TabViewer::default(), TabPatch::default());
        let mut step = || {
            let before = allocations();
            spec.write(&mut content);
            table.compute(&content, &mut scratch);
            diff.compute(table.held(), table.wanted());
            let who = Viewer {
                id: player(1),
                sees: &[],
                kept: &[],
            };
            viewer.patch(&who, &table, &diff, &mut scratch, &mut patch);
            table.commit();
            let changes = diff.changes().packets().count() + patch.own().packets().count();
            (allocations() - before, changes)
        };
        assert!(step().1 > 0);
        assert_eq!(step(), (0, 0));
    }
}
