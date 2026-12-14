use mcrs_voxel::ColumnPos;
use std::f64::consts::PI;
use std::num::NonZeroU32;

use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;

use crate::{FrequencyReduction, SpreadType, Spreading, StructurePlacement};
use mcrs_minecraft_numeric::Divisor;

pub const BIOME_SEARCH_QUARTS: i32 = 112 >> 2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpreadPlacement {
    pub salt: i32,
    pub frequency: f32,
    pub reduction: FrequencyReduction,
    pub exclusion_chunks: Option<i32>,
    pub spacing: Divisor<NonZeroU32>,
    pub separation: i32,
    pub spread_type: SpreadType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NonPositiveSpacing(pub i32);

#[derive(Debug, Clone, PartialEq)]
pub enum FrozenPlacement {
    RandomSpread {
        spread: SpreadPlacement,
        locate_offset: [i32; 3],
    },
    ConcentricRings {
        salt: i32,
        frequency: f32,
        reduction: FrequencyReduction,
        locate_offset: [i32; 3],
        distance: i32,
        spread: i32,
        count: i32,
    },
    DimensionOrigin,
}

impl FrozenPlacement {
    pub fn new(placement: &StructurePlacement) -> Result<Self, NonPositiveSpacing> {
        Ok(match placement {
            StructurePlacement::RandomSpread {
                spreading,
                spacing,
                separation,
                spread_type,
            } => Self::RandomSpread {
                spread: SpreadPlacement::new(spreading, spacing.0, separation.0, *spread_type)?,
                locate_offset: spreading.locate_offset.0,
            },
            StructurePlacement::ConcentricRings {
                spreading,
                distance,
                spread,
                count,
                ..
            } => Self::ConcentricRings {
                salt: spreading.salt.0,
                frequency: spreading.frequency.0 as f32,
                reduction: spreading.frequency_reduction_method,
                locate_offset: spreading.locate_offset.0,
                distance: distance.0,
                spread: spread.0,
                count: count.0,
            },
            StructurePlacement::DimensionOrigin {} => Self::DimensionOrigin,
        })
    }

    pub fn locate_offset(&self) -> [i32; 3] {
        match self {
            Self::RandomSpread { locate_offset, .. }
            | Self::ConcentricRings { locate_offset, .. } => *locate_offset,
            Self::DimensionOrigin => [0; 3],
        }
    }
}

impl SpreadPlacement {
    pub fn of(placement: &StructurePlacement) -> Result<Option<Self>, NonPositiveSpacing> {
        let StructurePlacement::RandomSpread {
            spreading,
            spacing,
            separation,
            spread_type,
        } = placement
        else {
            return Ok(None);
        };
        Self::new(spreading, spacing.0, separation.0, *spread_type).map(Some)
    }

    fn new(
        spreading: &Spreading,
        spacing: i32,
        separation: i32,
        spread_type: SpreadType,
    ) -> Result<Self, NonPositiveSpacing> {
        let spacing = Divisor::positive(spacing).ok_or(NonPositiveSpacing(spacing))?;
        Ok(Self {
            salt: spreading.salt.0,
            frequency: spreading.frequency.0 as f32,
            reduction: spreading.frequency_reduction_method,
            exclusion_chunks: spreading
                .exclusion_zone
                .as_ref()
                .map(|zone| zone.chunk_count.0),
            spacing,
            separation,
            spread_type,
        })
    }

    pub fn potential_chunk(&self, seed: i64, pos: ColumnPos) -> ColumnPos {
        let grid_x = self.spacing.floor_div(pos.x);
        let grid_z = self.spacing.floor_div(pos.z);
        let mut rng = LegacyRandom::large_feature_with_salt(seed, grid_x, grid_z, self.salt);
        let limit = self.spacing.get() - self.separation;
        let spread = |rng: &mut LegacyRandom| match self.spread_type {
            SpreadType::Linear => rng.next_i32_bound(limit),
            SpreadType::Triangular => (rng.next_i32_bound(limit) + rng.next_i32_bound(limit)) / 2,
        };
        let offset_x = spread(&mut rng);
        let offset_z = spread(&mut rng);
        ColumnPos::new(
            grid_x * self.spacing.get() + offset_x,
            grid_z * self.spacing.get() + offset_z,
        )
    }

    pub fn is_structure_chunk(
        &self,
        seed: i64,
        pos: ColumnPos,
        excluded: impl FnMut(ColumnPos) -> bool,
    ) -> bool {
        self.potential_chunk(seed, pos) == pos
            && frequency_gate(seed, self.salt, self.frequency, self.reduction, pos)
            && !self
                .exclusion_chunks
                .is_some_and(|range| excluded_in_range(range, pos, excluded))
    }
}

pub fn frequency_gate(
    seed: i64,
    salt: i32,
    frequency: f32,
    method: FrequencyReduction,
    pos: ColumnPos,
) -> bool {
    let ColumnPos { x, z } = pos;
    if frequency >= 1.0 {
        return true;
    }
    match method {
        FrequencyReduction::Default => {
            LegacyRandom::large_feature_with_salt(seed, salt, x, z).next_f32() < frequency
        }
        FrequencyReduction::LegacyType1 => {
            let region_x = x >> 4;
            let region_z = z >> 4;
            let mut rng = LegacyRandom::new((i64::from(region_x ^ (region_z << 4)) ^ seed) as u64);
            rng.next_i32();
            rng.next_i32_bound((1.0f32 / frequency) as i32) == 0
        }
        FrequencyReduction::LegacyType2 => {
            LegacyRandom::large_feature_with_salt(seed, x, z, 10387320).next_f32() < frequency
        }
        FrequencyReduction::LegacyType3 => {
            LegacyRandom::large_feature(seed, x, z).next_f64() < f64::from(frequency)
        }
    }
}

pub fn excluded_in_range(
    range: i32,
    pos: ColumnPos,
    mut excluded: impl FnMut(ColumnPos) -> bool,
) -> bool {
    (pos.x - range..=pos.x + range)
        .any(|x| (pos.z - range..=pos.z + range).any(|z| excluded(ColumnPos::new(x, z))))
}

pub(crate) fn try_remove<T>(items: &mut Vec<T>, index: usize) -> Option<T> {
    let mut before = index;
    items
        .extract_if(.., |_| match before.checked_sub(1) {
            Some(rest) => {
                before = rest;
                false
            }
            None => true,
        })
        .next()
}

pub(crate) fn take_random<T>(items: &mut Vec<T>, rng: &mut LegacyRandom) -> Option<T> {
    let bound = i32::try_from(items.len()).ok().filter(|&len| len > 0)?;
    let index = rng.next_i32_bound(bound) as usize;
    try_remove(items, index)
}

pub fn select_with_removal<T: Copy>(
    seed: i64,
    pos: ColumnPos,
    entries: &[(T, i32)],
    mut try_start: impl FnMut(T) -> bool,
) -> Option<T> {
    if let [(only, _)] = entries {
        return try_start(*only).then_some(*only);
    }
    let mut options = entries.to_vec();
    let mut rng = LegacyRandom::large_feature(seed, pos.x, pos.z);
    let mut total: i32 = options.iter().map(|(_, weight)| weight).sum();
    while !options.is_empty() {
        let mut choice = rng.next_i32_bound(total);
        let Some((selected, weight)) = options
            .iter()
            .position(|(_, weight)| {
                choice -= weight;
                choice < 0
            })
            .and_then(|index| try_remove(&mut options, index))
        else {
            break;
        };
        if try_start(selected) {
            return Some(selected);
        }
        total -= weight;
    }
    None
}

fn java_round(value: f64) -> i32 {
    let floor = value.floor();
    (if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }) as i32
}

#[cfg(test)]
pub fn ring_positions(
    seed: i64,
    distance: i32,
    spread: i32,
    count: i32,
    mut find: impl FnMut(ColumnPos, &mut LegacyRandom) -> Option<ColumnPos>,
) -> Vec<ColumnPos> {
    ring_starts(seed, distance, spread, count)
        .into_iter()
        .map(|(initial, mut fork)| find(initial, &mut fork).unwrap_or(initial))
        .collect()
}

pub fn ring_starts(
    seed: i64,
    distance: i32,
    spread: i32,
    count: i32,
) -> Vec<(ColumnPos, LegacyRandom)> {
    let mut rng = LegacyRandom::new(seed as u64);
    let mut angle = rng.next_f64() * PI * 2.0;
    let mut position_in_circle = 0;
    let mut circle = 0;
    let mut spread = spread;
    let mut starts = Vec::with_capacity(count as usize);
    for i in 0..count {
        let dist = f64::from(4 * distance + distance * circle * 6)
            + (rng.next_f64() - 0.5) * (f64::from(distance) * 2.5);
        let initial_x = java_round(angle.cos() * dist);
        let initial_z = java_round(angle.sin() * dist);
        starts.push((ColumnPos::new(initial_x, initial_z), rng.fork()));
        angle += PI * 2.0 / f64::from(spread);
        position_in_circle += 1;
        if position_in_circle == spread {
            circle += 1;
            position_in_circle = 0;
            spread += 2 * spread / (circle + 1);
            spread = spread.min(count - i);
            angle += rng.next_f64() * PI * 2.0;
        }
    }
    starts
}

pub fn scan_biome_window(
    initial: ColumnPos,
    fork: &mut LegacyRandom,
    admits: impl FnOnce(i32, i32, i32) -> Vec<bool>,
) -> Option<ColumnPos> {
    const SIDE: usize = (2 * BIOME_SEARCH_QUARTS + 1) as usize;
    let side = SIDE as i32;
    let middle = initial.middle_block(0);
    let first_x = (middle.x >> 2) - BIOME_SEARCH_QUARTS;
    let first_z = (middle.z >> 2) - BIOME_SEARCH_QUARTS;
    let cells = admits(first_x, first_z, side);
    debug_assert_eq!(cells.len(), (side * side) as usize);
    let mut result = None;
    let mut found = 0;
    let (lines, _) = cells.as_chunks::<SIDE>();
    for (row, line) in (0..side).zip(lines) {
        for (column, &admitted) in (0..side).zip(line) {
            if !admitted {
                continue;
            }
            if result.is_none() || fork.next_i32_bound(found + 1) == 0 {
                result = Some((first_x + column, first_z + row));
            }
            found += 1;
        }
    }
    result.map(|(quart_x, quart_z)| ColumnPos::new((quart_x << 2) >> 4, (quart_z << 2) >> 4))
}

pub fn fixed_biome_window(initial: ColumnPos, fork: &mut LegacyRandom) -> ColumnPos {
    let radius = BIOME_SEARCH_QUARTS << 2;
    let middle = initial.middle_block(0);
    let x = middle.x - radius + fork.next_i32_bound(radius * 2 + 1);
    let z = middle.z - radius + fork.next_i32_bound(radius * 2 + 1);
    ColumnPos::new(x >> 4, z >> 4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::iter;

    const SEED: i64 = -4_172_144_997_902_289_642;

    #[test]
    fn take_random_drains_every_item_exactly_once() {
        let mut rng = LegacyRandom::large_feature(SEED, 3, -7);
        for len in [1usize, 2, 7, 64] {
            let mut items: Vec<usize> = (0..len).collect();
            let mut taken: Vec<usize> =
                iter::from_fn(|| take_random(&mut items, &mut rng)).collect();
            taken.sort_unstable();
            assert_eq!(
                taken,
                (0..len).collect::<Vec<_>>(),
                "a bound of {len} draws inside the list"
            );
        }
    }

    #[test]
    fn spacing_zero_is_an_error_and_a_ring_is_not_a_spread() {
        let spread: StructurePlacement = serde_json::from_str(
            r#"{"type":"minecraft:random_spread","salt":1,"spacing":0,"separation":0}"#,
        )
        .unwrap();
        assert_eq!(SpreadPlacement::of(&spread), Err(NonPositiveSpacing(0)));
        assert_eq!(
            SpreadPlacement::of(&StructurePlacement::DimensionOrigin {}),
            Ok(None)
        );
    }

    fn linear(spacing: i32, separation: i32, spread_type: SpreadType) -> SpreadPlacement {
        SpreadPlacement {
            salt: 14357617,
            frequency: 1.0,
            reduction: FrequencyReduction::Default,
            exclusion_chunks: None,
            spacing: Divisor::positive(spacing).unwrap(),
            separation,
            spread_type,
        }
    }

    #[test]
    fn a_negative_coordinate_rounds_its_cell_toward_negative_infinity() {
        let placement = linear(34, 8, SpreadType::Linear);
        let ColumnPos { x, z } = placement.potential_chunk(SEED, ColumnPos::new(-1, -35));
        assert!((-34..-8).contains(&x), "{x}");
        assert!((-68..-42).contains(&z), "{z}");
        for other in [(-34, -68), (-9, -35), (-20, -50)] {
            assert_eq!(
                placement.potential_chunk(SEED, other.into()),
                ColumnPos::new(x, z)
            );
        }
        assert_ne!(
            placement.potential_chunk(SEED, ColumnPos::new(0, 0)),
            ColumnPos::new(x, z)
        );
    }

    #[test]
    fn a_triangular_spread_is_the_integer_mean_of_two_linear_draws() {
        let placement = linear(20, 11, SpreadType::Triangular);
        let mut replay = LegacyRandom::large_feature_with_salt(SEED, 3, -2, placement.salt);
        let (a, b, c, d) = (
            replay.next_i32_bound(9),
            replay.next_i32_bound(9),
            replay.next_i32_bound(9),
            replay.next_i32_bound(9),
        );
        assert_eq!(
            placement.potential_chunk(SEED, ColumnPos::new(65, -40)),
            ColumnPos::new(60 + (a + b) / 2, -40 + (c + d) / 2)
        );
    }

    #[test]
    fn a_start_chunk_is_the_one_its_cell_names() {
        let placement = linear(34, 8, SpreadType::Linear);
        let start = placement.potential_chunk(SEED, ColumnPos::new(100, 100));
        let ColumnPos { x, z } = start;
        assert!(placement.is_structure_chunk(SEED, start, |_| false));
        assert!(!placement.is_structure_chunk(SEED, ColumnPos::new(x + 1, z), |_| false));
        let neighbour = SpreadPlacement {
            exclusion_chunks: Some(2),
            ..placement
        };
        assert!(
            !neighbour.is_structure_chunk(SEED, start, |test| test == ColumnPos::new(x - 2, z + 2))
        );
        assert!(neighbour.is_structure_chunk(SEED, start, |test| test == ColumnPos::new(x - 3, z)));
    }

    #[test]
    fn a_full_frequency_never_draws() {
        for method in [
            FrequencyReduction::Default,
            FrequencyReduction::LegacyType1,
            FrequencyReduction::LegacyType2,
            FrequencyReduction::LegacyType3,
        ] {
            assert!(frequency_gate(SEED, 1, 1.0, method, ColumnPos::new(7, -3)));
        }
    }

    #[test]
    fn the_pillager_outpost_gate_keys_on_the_region() {
        let (region_x, region_z) = (7 >> 4, -3 >> 4);
        let mut rng = LegacyRandom::new((i64::from(region_x ^ (region_z << 4)) ^ SEED) as u64);
        rng.next_i32();
        let expected = rng.next_i32_bound(5) == 0;
        assert_eq!(
            frequency_gate(
                SEED,
                1,
                0.2,
                FrequencyReduction::LegacyType1,
                ColumnPos::new(7, -3)
            ),
            expected
        );
    }

    #[test]
    fn removal_shifts_the_draw_to_the_remaining_entries() {
        let entries = [('a', 3), ('b', 5), ('c', 2)];
        let mut tried = Vec::new();
        let picked = select_with_removal(SEED, ColumnPos::new(4, 9), &entries, |entry| {
            tried.push(entry);
            false
        });
        assert_eq!(picked, None);
        let last = *tried.last().unwrap();
        tried.sort_unstable();
        assert_eq!(tried, ['a', 'b', 'c']);

        let mut tried = Vec::new();
        let picked = select_with_removal(SEED, ColumnPos::new(4, 9), &entries, |entry| {
            tried.push(entry);
            entry == last
        });
        assert_eq!(picked, Some(last));
        assert_eq!(tried.len(), 3);

        let mut tried = Vec::new();
        assert_eq!(
            select_with_removal(SEED, ColumnPos::new(4, 9), &entries[..1], |entry| {
                tried.push(entry);
                true
            }),
            Some('a')
        );
        assert_eq!(tried, ['a']);
    }

    #[test]
    fn rings_grow_by_two_thirds_and_the_last_takes_what_remains() {
        let positions = ring_positions(SEED, 32, 3, 128, |_, _| None);
        assert_eq!(positions.len(), 128);
        let mut per_ring = [0usize; 8];
        for ColumnPos { x, z } in positions {
            let radius = f64::from(x * x + z * z).sqrt();
            let ring = ((radius - 4.0 * 32.0) / (6.0 * 32.0)).round();
            assert!((0.0..8.0).contains(&ring), "({x}, {z}) radius {radius}");
            let centre = 4.0 * 32.0 + 6.0 * 32.0 * ring;
            assert!(
                (radius - centre).abs() <= 1.25 * 32.0 + 1.5,
                "({x}, {z}) radius {radius} ring {ring}"
            );
            per_ring[ring as usize] += 1;
        }
        assert_eq!(per_ring, [3, 6, 10, 15, 21, 28, 36, 9]);
    }

    #[test]
    fn a_snapped_ring_position_is_the_reservoir_pick_in_chunks() {
        let mut window = (0, 0);
        let positions = ring_positions(SEED, 32, 3, 1, |initial, fork| {
            scan_biome_window(initial, fork, |first_x, first_z, side| {
                window = (first_x, first_z);
                (0..side * side).map(|cell| cell == 3 * side + 10).collect()
            })
        });
        let (quart_x, quart_z) = (window.0 + 10, window.1 + 3);
        assert_eq!(
            positions,
            vec![ColumnPos::new((quart_x << 2) >> 4, (quart_z << 2) >> 4)]
        );
    }

    #[test]
    fn a_fixed_source_draws_one_block_offset_per_axis() {
        let mut replay = LegacyRandom::new(SEED as u64);
        let angle = replay.next_f64() * PI * 2.0;
        let dist = 4.0 * 32.0 + (replay.next_f64() - 0.5) * 80.0;
        let (ix, iz) = (
            java_round(angle.cos() * dist),
            java_round(angle.sin() * dist),
        );
        let mut fork = replay.fork();
        let (dx, dz) = (fork.next_i32_bound(225), fork.next_i32_bound(225));
        let positions = ring_positions(SEED, 32, 3, 1, |initial, fork| {
            Some(fixed_biome_window(initial, fork))
        });
        assert_eq!(
            positions,
            vec![ColumnPos::new(
                ((ix << 4) + 8 - 112 + dx) >> 4,
                ((iz << 4) + 8 - 112 + dz) >> 4
            )]
        );
    }

    #[test]
    fn java_round_breaks_ties_upward() {
        assert_eq!(java_round(-2.5), -2);
        assert_eq!(java_round(2.5), 3);
        assert_eq!(java_round(-2.6), -3);
        assert_eq!(java_round(0.49999999999999994), 0);
    }
}
