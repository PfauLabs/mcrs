use glam::DVec3;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid};
use mcrs_minecraft_mob_ai::{PlayerFlags, PlayerRow, PlayerTable};

fn row(id: u64, x: f64, z: f64) -> PlayerRow {
    PlayerRow {
        player: EntityId(id),
        key: EntityUuid::from_u128(u128::from(id)),
        position: DVec3::new(x, 64.0, z),
        eye_height: 1.62,
        flags: PlayerFlags::ALIVE,
        visibility: 1.0,
        vehicle: None,
    }
}

fn near(table: &PlayerTable, at: DVec3, range: f64) -> Vec<u64> {
    let mut out = Vec::new();
    table.collect_near(at, range, &mut out);
    out.iter().map(|row| row.player.0).collect()
}

#[test]
fn collect_near_returns_the_box_in_key_order() {
    let rows = [
        row(5, -16.5, -1.0),
        row(2, 3.0, 3.0),
        row(4, 11.0, 0.0),
        row(9, 11.01, 0.0),
        row(3, -20.0, 0.0),
        row(1, -11.0, 0.0),
        row(6, 0.0, -11.0),
        row(7, 0.0, -11.01),
        row(8, 500.0, 500.0),
    ];
    let table = PlayerTable::new(rows);
    assert_eq!(
        near(&table, DVec3::new(0.0, 64.0, 0.0), 10.0),
        [1, 2, 4, 6],
        "box edge at 11 is inside, 11.01 is outside; keys order the result"
    );
    assert_eq!(
        near(&table, DVec3::new(-17.0, 64.0, 0.0), 1.0),
        [5],
        "a row left of a negative column boundary"
    );
    assert_eq!(
        near(&table, DVec3::new(-16.0, 64.0, 0.0), 1.0),
        [5],
        "the box spans columns -2 and -1"
    );
}

#[test]
fn rebuild_in_place_equals_a_fresh_table() {
    let first = [row(1, 0.0, 0.0), row(2, 40.0, 40.0), row(3, -5.0, 5.0)];
    let second = [row(9, 1.0, 1.0), row(4, -30.0, 2.0)];
    let mut table = PlayerTable::new(first);
    table.rebuild(second);
    let fresh = PlayerTable::new(second);
    assert_eq!(table, fresh);
    let at = DVec3::new(0.0, 64.0, 0.0);
    assert_eq!(near(&table, at, 40.0), near(&fresh, at, 40.0));
    assert_eq!(table.len(), 2);
}
