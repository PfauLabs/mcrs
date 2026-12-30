extern crate std;

use alloc::vec::Vec;

use mcrs_voxel::{BlockPos, ColumnPos};
use serde::Deserialize;

use crate::first_spawn::tested_columns;

#[derive(Deserialize)]
struct Fixture {
    spawns: Vec<Spawn>,
}

#[derive(Deserialize)]
struct Spawn {
    start_column: [i32; 2],
    column_index: Option<usize>,
    spawn: [i32; 3],
}

#[test]
fn the_column_of_each_recorded_spawn_has_its_recorded_index() {
    let path = "../../../../docs/spec/fixtures/persistence/first-spawn.json";
    let fixture: Fixture = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let mut found = fixture.spawns;
    found.retain(|case| case.column_index.is_some());
    assert!(!found.is_empty());
    for case in found {
        let [x, y, z] = case.spawn;
        let column = ColumnPos::from(BlockPos::new(x, y, z));
        let [x, z] = case.start_column;
        let index = tested_columns(ColumnPos::new(x, z)).position(|tested| tested == column);
        assert_eq!(index, case.column_index, "{:?}", case.spawn);
    }
}
