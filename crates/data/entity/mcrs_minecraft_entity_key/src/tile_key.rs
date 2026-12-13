use core::num::NonZeroU32;

use glam::DVec3;

pub const TILE_WIDTH: NonZeroU32 = match NonZeroU32::new(32) {
    Some(width) => width,
    None => NonZeroU32::MIN,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileKey {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl TileKey {
    #[must_use]
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    #[must_use]
    pub fn at(position: DVec3) -> Self {
        let width = f64::from(TILE_WIDTH.get());
        Self::new(
            floor_by_truncation(position.x / width),
            0,
            floor_by_truncation(position.z / width),
        )
    }
}

#[must_use]
pub fn floor_by_truncation(value: f64) -> i32 {
    let truncated = value as i32;
    truncated.saturating_sub(i32::from(f64::from(truncated) > value))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
