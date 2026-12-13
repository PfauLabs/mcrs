use glam::DVec3;
use mcrs_minecraft_entity_key::{TileKey, floor_by_truncation};

#[test]
fn a_tile_holds_32_blocks_from_its_low_edge_on_both_signs() {
    let cases = [
        (DVec3::new(0.0, 300.0, 31.999), TileKey::new(0, 0, 0)),
        (DVec3::new(32.0, -64.0, 64.0), TileKey::new(1, 0, 2)),
        (DVec3::new(-0.001, 0.0, -32.0), TileKey::new(-1, 0, -1)),
        (DVec3::new(-32.001, 0.0, -64.5), TileKey::new(-2, 0, -3)),
    ];
    for (position, tile) in cases {
        assert_eq!(TileKey::at(position), tile, "the tile of {position}");
    }
}

#[test]
fn floor_by_truncation_matches_floor_for_every_class_of_f64() {
    let edges = [
        0.0,
        -0.0,
        0.5,
        -0.5,
        1.0e-7,
        -1.0e-7,
        f64::MIN_POSITIVE,
        -f64::MIN_POSITIVE,
        3.0e7,
        -3.0e7,
        -3.0e7 - 0.5,
        29_999_999.999_999_996,
        -29_999_999.999_999_996,
        f64::from(i32::MAX),
        f64::from(i32::MAX) + 0.5,
        f64::from(i32::MIN),
        f64::from(i32::MIN) - 0.5,
        f64::from(i32::MIN) + 0.5,
        1.0e300,
        -1.0e300,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let random = (0..1_000_000).flat_map(|_| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let unit = (state >> 11) as f64 / (1_u64 << 53) as f64;
        [f64::from_bits(state), unit * 6.0e7 - 3.0e7]
    });
    let integers = (-1000..=1000).flat_map(|whole: i32| {
        let whole = f64::from(whole);
        [
            whole,
            whole.next_down(),
            whole.next_up(),
            whole * 30_000.0 + 0.25,
        ]
    });
    for value in edges.into_iter().chain(random).chain(integers) {
        assert_eq!(
            floor_by_truncation(value),
            value.floor() as i32,
            "{value:e}"
        );
    }
}
