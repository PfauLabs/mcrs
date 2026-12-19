use glam::DVec3;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_body_grid::TileRows;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_entity_key::{EntityUuid, TileKey};
use mcrs_minecraft_physics_fixtures::TestFixture;

fn rebuild(grid: &mut BodyGrid, rows: &[GridRow]) {
    let mut parts = [TileRows::default(), TileRows::default()];
    for (index, row) in rows.iter().enumerate() {
        grid.stage(&mut parts[index % 2], *row);
    }
    grid.rebuild(
        &mut parts,
        |parts| parts.iter_mut().for_each(TileRows::sort),
        |tiles, parts| tiles.iter_mut().for_each(|tile| tile.fill(parts)),
    );
}

fn built(rows: &[GridRow]) -> BodyGrid {
    let mut grid = BodyGrid::default();
    rebuild(&mut grid, rows);
    grid
}

#[test]
fn a_row_is_found_by_its_key_in_the_tile_of_its_position() {
    let rows = [
        TestFixture::mob(1, 0.5, 0.5),
        TestFixture::mob(2, 0.6, 0.5),
        TestFixture::mob(3, 100.5, 0.5),
    ];
    let grid = built(&rows);
    let cases = [
        (
            "the second row of a bucket",
            DVec3::new(0.7, 0.0, 0.5),
            2,
            Some(1),
        ),
        (
            "a row of another tile",
            DVec3::new(100.2, 0.0, 0.9),
            3,
            Some(2),
        ),
        ("a key of another tile", DVec3::new(0.5, 0.0, 0.5), 3, None),
        ("a key with no row", DVec3::new(0.5, 0.0, 0.5), 9, None),
    ];
    for (case, position, key, expected) in cases {
        let key = EntityUuid::from_u128(key);
        let found = grid
            .tile(TileKey::at(position))
            .rows()
            .iter()
            .find(|row| row.key == key);
        assert_eq!(found, expected.map(|index: usize| &rows[index]), "{case}");
    }
}

#[test]
fn a_grid_after_its_history_equals_a_grid_built_from_the_last_tick() {
    let wide = GridRow {
        half_width: 2.0,
        ..TestFixture::mob(1, 0.5, 0.5)
    };
    let narrow = TestFixture::mob(2, 0.5, 0.5);
    let far = TestFixture::mob(3, 100.5, 0.5);
    let left = |ticks: usize| {
        [vec![narrow, far]]
            .into_iter()
            .chain(vec![vec![narrow]; ticks])
    };
    let cases: [(&str, Vec<Vec<GridRow>>, bool); 4] = [
        ("a reach that shrinks", vec![vec![wide], vec![narrow]], true),
        (
            "a tile new to the grid",
            vec![vec![narrow], vec![narrow, far]],
            true,
        ),
        ("a tile empty for 599 ticks", left(599).collect(), false),
        ("a tile empty for 600 ticks", left(600).collect(), true),
    ];
    for (case, history, equal) in cases {
        let mut grid = BodyGrid::default();
        for rows in &history {
            rebuild(&mut grid, rows);
        }
        let last = history.last().map_or(&[][..], Vec::as_slice);
        assert_eq!(grid == built(last), equal, "{case}");
    }
}
