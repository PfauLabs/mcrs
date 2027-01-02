use crate::random_direction::random_direction;
use rustc_hash::FxHashMap as HashMap;
use std::sync::Arc;

use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_noise::stack::{NoiseStack, Octave};
use mcrs_minecraft_numeric::remap_clamped;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_value_provider::{IntProvider, pick_weighted_by};
use mcrs_minecraft_worldgen_feature::placer::{
    BlockLayout, Predicate, Site, WorldGenVolume, with_digit,
};
use mcrs_voxel::BlockPos;

pub type SharedNoise = Arc<NoiseStack<Octave>>;

#[derive(Clone, Debug)]
pub enum StateProvider {
    Simple(VoxelId),
    Weighted(Vec<(VoxelId, i32)>),
    RuleBased {
        fallback: Option<Box<StateProvider>>,
        rules: Vec<(Predicate, StateProvider)>,
    },
    RandomizedInt {
        source: Box<StateProvider>,
        property: Arc<HashMap<Id<Block>, IntProperty>>,
        values: IntProvider,
    },
    Rotated {
        source: Box<StateProvider>,
        direction: Option<Direction>,
        rotations: Arc<HashMap<Id<Block>, Rotations>>,
    },
    RandomBlock(Vec<VoxelId>),
    CopyProperties(Box<StateProvider>),
    Noise {
        noise: SharedNoise,
        scale: f32,
        states: Vec<VoxelId>,
    },
    NoiseThreshold {
        noise: SharedNoise,
        scale: f32,
        threshold: f32,
        high_chance: f32,
        default_state: VoxelId,
        low_states: Vec<VoxelId>,
        high_states: Vec<VoxelId>,
    },
    DualNoise {
        slow_noise: SharedNoise,
        slow_scale: f32,
        variety_min: i32,
        variety_max: i32,
        noise: SharedNoise,
        scale: f32,
        states: Vec<VoxelId>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntProperty {
    pub base: u16,
    pub stride: u16,
    pub count: u16,
    pub min: i32,
}

impl IntProperty {
    pub(crate) fn set(&self, state: VoxelId, value: i32) -> VoxelId {
        let index = value - self.min;
        if !(0..i32::from(self.count)).contains(&index) {
            return state;
        }
        with_digit(state, self.base, self.stride, self.count, index as u16)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectionProperty {
    pub base: u16,
    pub stride: u16,
    pub count: u16,
    pub by_direction: [Option<u16>; 6],
}

impl DirectionProperty {
    fn set(&self, state: VoxelId, direction: Direction) -> VoxelId {
        let Some(&Some(index)) = self.by_direction.get(direction as usize) else {
            return state;
        };
        with_digit(state, self.base, self.stride, self.count, index)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rotations {
    pub axis: Option<DirectionProperty>,
    pub facing: Option<DirectionProperty>,
    pub horizontal_facing: Option<DirectionProperty>,
}

impl Rotations {
    pub(crate) fn rotate(&self, state: VoxelId, direction: Direction) -> VoxelId {
        let mut state = state;
        if let Some(axis) = &self.axis {
            state = axis.set(state, direction);
        }
        if let Some(facing) = &self.facing {
            state = facing.set(state, direction);
        }
        if let Some(horizontal) = &self.horizontal_facing
            && !direction.is_vertical()
        {
            state = horizontal.set(state, direction);
        }
        state
    }
}

fn block_id(position: usize, blocks: usize) -> Option<Id<Block>> {
    u16::try_from(position)
        .ok()
        .and_then(|number| Id::checked(number, blocks))
}

pub fn rotation_table(layouts: &[BlockLayout]) -> HashMap<Id<Block>, Rotations> {
    let direction_property =
        |layout: &BlockLayout, name: &str, text: fn(Direction) -> &'static str| {
            let property = layout.property(name)?;
            Some(DirectionProperty {
                base: layout.base,
                stride: property.stride,
                count: property.values.len() as u16,
                by_direction: Direction::ALL.map(|direction| {
                    property
                        .values
                        .iter()
                        .position(|value| &**value == text(direction))
                        .map(|index| index as u16)
                }),
            })
        };
    layouts
        .iter()
        .enumerate()
        .filter_map(|(block, layout)| {
            let rotations = Rotations {
                axis: direction_property(layout, "axis", |direction| direction.axis().name()),
                facing: direction_property(layout, "facing", |direction| direction.name()),
                horizontal_facing: direction_property(layout, "horizontal_facing", |direction| {
                    direction.name()
                }),
            };
            (rotations != Rotations::default())
                .then(|| block_id(block, layouts.len()))
                .flatten()
                .map(|block| (block, rotations))
        })
        .collect()
}

pub fn int_property_table(layouts: &[BlockLayout], name: &str) -> HashMap<Id<Block>, IntProperty> {
    layouts
        .iter()
        .enumerate()
        .filter_map(|(block, layout)| {
            let property = layout.property(name)?;
            let ints: Vec<i32> = property
                .values
                .iter()
                .map(|value| value.parse().ok())
                .collect::<Option<_>>()?;
            let min = *ints.first()?;
            let block = block_id(block, layouts.len())?;
            (ints.iter().enumerate().all(|(i, v)| *v == min + i as i32)).then_some((
                block,
                IntProperty {
                    base: layout.base,
                    stride: property.stride,
                    count: ints.len() as u16,
                    min,
                },
            ))
        })
        .collect()
}

impl StateProvider {
    pub fn state<W: WorldGenVolume>(&self, site: &mut Site<'_, W>, pos: BlockPos) -> VoxelId {
        self.optional_state(site, pos)
            .unwrap_or_else(|| site.get(pos))
    }

    pub fn optional_state<W: WorldGenVolume>(
        &self,
        site: &mut Site<'_, W>,
        pos: BlockPos,
    ) -> Option<VoxelId> {
        match self {
            StateProvider::Simple(state) => Some(*state),
            StateProvider::Weighted(entries) => {
                pick_weighted_by(entries, |(_, weight)| *weight, site.rng).map(|(state, _)| *state)
            }
            StateProvider::RuleBased { fallback, rules } => {
                rule_based_state(fallback.as_deref(), rules, site, pos)
            }
            StateProvider::RandomizedInt {
                source,
                property,
                values,
            } => {
                let state = source.state(site, pos);
                let Some(property) = site
                    .states
                    .block_of(state)
                    .and_then(|block| property.get(&block))
                else {
                    return Some(state);
                };
                Some(property.set(state, values.sample(site.rng)))
            }
            StateProvider::Rotated {
                source,
                direction,
                rotations,
            } => {
                let direction = direction.unwrap_or_else(|| random_direction(site.rng));
                let state = source.state(site, pos);
                Some(
                    site.states
                        .block_of(state)
                        .and_then(|block| rotations.get(&block))
                        .map_or(state, |rotations| rotations.rotate(state, direction)),
                )
            }
            StateProvider::RandomBlock(states) => {
                if states.is_empty() {
                    return None;
                }
                pick_state(states, site.rng)
            }
            StateProvider::CopyProperties(source) => {
                let state = source.state(site, pos);
                let current = site.get(pos);
                Some(site.states.with_properties_of(state, current))
            }
            StateProvider::Noise {
                noise,
                scale,
                states,
            } => state_at_noise(states, noise_value(noise, pos, f64::from(*scale))),
            StateProvider::NoiseThreshold {
                noise,
                scale,
                threshold,
                high_chance,
                default_state,
                low_states,
                high_states,
            } => {
                let local = noise_value(noise, pos, f64::from(*scale));
                if f64::from(local) < f64::from(*threshold) {
                    return pick_state(low_states, site.rng);
                }
                if site.rng.next_f32() < *high_chance {
                    return pick_state(high_states, site.rng);
                }
                Some(*default_state)
            }
            StateProvider::DualNoise {
                slow_noise,
                slow_scale,
                variety_min,
                variety_max,
                noise,
                scale,
                states,
            } => {
                let variety = remap_clamped(
                    f64::from(slow_noise_value(slow_noise, pos, *slow_scale)),
                    -1.0,
                    1.0,
                    f64::from(*variety_min),
                    f64::from(*variety_max + 1),
                ) as i32;
                let i = index_at_noise(
                    variety.max(0) as usize,
                    noise_value(noise, pos, f64::from(*scale)),
                ) as i32;
                let offset = BlockPos::new(pos.x + i * 54545, pos.y, pos.z + i * 34234);
                state_at_noise(states, slow_noise_value(slow_noise, offset, *slow_scale))
            }
        }
    }
}

fn rule_based_state<W: WorldGenVolume>(
    fallback: Option<&StateProvider>,
    rules: &[(Predicate, StateProvider)],
    site: &mut Site<'_, W>,
    pos: BlockPos,
) -> Option<VoxelId> {
    for (predicate, then) in rules {
        if predicate.test(site, pos)
            && let Some(state) = then.optional_state(site, pos)
        {
            return Some(state);
        }
    }
    fallback.and_then(|provider| provider.optional_state(site, pos))
}

fn pick_state(states: &[VoxelId], rng: &mut WorldgenRandom) -> Option<VoxelId> {
    states
        .get(rng.next_i32_bound(states.len() as i32) as usize)
        .copied()
}

fn noise_value(noise: &NoiseStack<Octave>, pos: BlockPos, scale: f64) -> f32 {
    noise.get(
        f64::from(pos.x) * scale,
        f64::from(pos.y) * scale,
        f64::from(pos.z) * scale,
    )
}

fn slow_noise_value(noise: &NoiseStack<Octave>, pos: BlockPos, scale: f32) -> f32 {
    noise.get(
        f64::from(pos.x as f32 * scale),
        f64::from(pos.y as f32 * scale),
        f64::from(pos.z as f32 * scale),
    )
}

fn state_at_noise(states: &[VoxelId], noise: f32) -> Option<VoxelId> {
    states.get(index_at_noise(states.len(), noise)).copied()
}

fn index_at_noise(len: usize, noise: f32) -> usize {
    let placement = ((1.0 + noise) / 2.0).clamp(0.0, 0.9999);
    (placement * len as f32) as usize
}

#[cfg(test)]
mod tests {
    use glam::IVec3;
    use mcrs_minecraft_worldgen_feature::placer::mask_of;
    use std::sync::Arc;

    use mcrs_minecraft_noise::normal;
    use mcrs_minecraft_random::legacy::LegacyRandom;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_value_provider::{DispatchedIntProvider, IntProvider};
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, PropertyLayout};

    use super::*;
    use mcrs_minecraft_worldgen_fixtures::AIR;
    use mcrs_minecraft_worldgen_fixtures::BoxRegion;

    const A: VoxelId = VoxelId(11);
    const B: VoxelId = VoxelId(22);
    const C: VoxelId = VoxelId(33);
    const ORIGIN: BlockPos = BlockPos::new(4, 70, -9);

    fn rng() -> WorldgenRandom {
        WorldgenRandom::new(0x5eed_1234)
    }

    fn assert_draws(
        provider: &StateProvider,
        volume: &mut BoxRegion,
        expected: impl Fn(&mut WorldgenRandom),
    ) -> VoxelId {
        let mut actual = rng();
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume,
            states: &world,
            denied: &mut denied,
            rng: &mut actual,
        };
        let state = provider.state(&mut site, ORIGIN);
        let mut replay = rng();
        expected(&mut replay);
        assert_eq!(actual, replay, "draw sequence");
        state
    }

    #[test]
    fn weighted_draws_one_int_and_walks_the_cumulative_weights() {
        let mut volume = BoxRegion::arena();
        let provider = StateProvider::Weighted(vec![(A, 1), (B, 0), (C, 3)]);
        let state = assert_draws(&provider, &mut volume, |replay| {
            replay.next_i32_bound(4);
        });

        let selection = rng().next_i32_bound(4);
        assert_eq!(state, if selection < 1 { A } else { C });
    }

    #[test]
    fn rule_based_draws_only_inside_the_branch_it_takes() {
        let mut volume = BoxRegion::arena_with([((4, 70, -9), B)]);
        let provider = StateProvider::RuleBased {
            fallback: Some(Box::new(StateProvider::Weighted(vec![(C, 5)]))),
            rules: vec![
                (
                    Predicate::MatchingStates {
                        offset: IVec3::ZERO,
                        states: mask_of([A]),
                    },
                    StateProvider::Weighted(vec![(A, 7)]),
                ),
                (
                    Predicate::MatchingStates {
                        offset: IVec3::ZERO,
                        states: mask_of([B]),
                    },
                    StateProvider::Simple(A),
                ),
            ],
        };
        assert_eq!(assert_draws(&provider, &mut volume, |_| {}), A);
    }

    #[test]
    fn rule_based_falls_back_when_no_rule_matches() {
        let mut volume = BoxRegion::arena_with([((4, 70, -9), C)]);
        let provider = StateProvider::RuleBased {
            fallback: Some(Box::new(StateProvider::Weighted(vec![(B, 5)]))),
            rules: vec![(
                Predicate::MatchingStates {
                    offset: IVec3::ZERO,
                    states: mask_of([A]),
                },
                StateProvider::Simple(A),
            )],
        };
        let state = assert_draws(&provider, &mut volume, |replay| {
            replay.next_i32_bound(5);
        });
        assert_eq!(state, B);
    }

    #[test]
    fn rule_based_without_a_fallback_keeps_the_block_that_is_there() {
        let mut volume = BoxRegion::arena_with([((4, 70, -9), C)]);
        let provider = StateProvider::RuleBased {
            fallback: None,
            rules: Vec::new(),
        };
        assert_eq!(assert_draws(&provider, &mut volume, |_| {}), C);
    }

    fn laid_out() -> BoxRegion {
        let text =
            |values: &[&str]| -> Arc<[Arc<str>]> { values.iter().map(|v| Arc::from(*v)).collect() };
        let mut volume = BoxRegion::arena();
        volume.world.block_of_state = (0..64).map(|_| Block::Air.id()).collect();
        volume.world.layouts = Arc::new([BlockLayout {
            base: 0,
            properties: vec![
                PropertyLayout {
                    name: Arc::from("axis"),
                    values: text(&["x", "y", "z"]),
                    stride: 8,
                },
                PropertyLayout {
                    name: Arc::from("age"),
                    values: text(&["0", "1", "2", "3", "4", "5", "6", "7"]),
                    stride: 1,
                },
            ],
        }]);
        volume
    }

    #[test]
    fn randomized_int_draws_the_value_only_when_the_property_is_there() {
        let mut volume = laid_out();
        let values = IntProvider::Dispatched(DispatchedIntProvider::Uniform {
            min_inclusive: 2,
            max_inclusive: 5,
        });
        let table = |name: &str| Arc::new(int_property_table(&volume.world.layouts, name));
        let (age, level) = (table("age"), table("level"));
        let present = StateProvider::RandomizedInt {
            source: Box::new(StateProvider::Simple(A)),
            property: age,
            values: values.clone(),
        };
        let state = assert_draws(&present, &mut volume, |replay| {
            replay.next_int_between_inclusive(2, 5);
        });
        assert_eq!(
            state.0,
            A.0 - 3 + rng().next_int_between_inclusive(2, 5) as u16,
            "the age digit of A is 3"
        );

        let absent = StateProvider::RandomizedInt {
            source: Box::new(StateProvider::Simple(A)),
            property: level,
            values,
        };
        assert_eq!(assert_draws(&absent, &mut volume, |_| {}), A);
    }

    #[test]
    fn rotated_draws_a_direction_only_when_the_asset_names_none() {
        let mut volume = laid_out();
        let rotations = Arc::new(rotation_table(&volume.world.layouts));
        let free = StateProvider::Rotated {
            source: Box::new(StateProvider::Simple(A)),
            direction: None,
            rotations: rotations.clone(),
        };
        let state = assert_draws(&free, &mut volume, |replay| {
            replay.next_i32_bound(6);
        });
        let drawn = random_direction(&mut rng());
        assert_eq!(
            state.0,
            A.0 - 8 + 8 * drawn.axis() as u16,
            "the axis digit of A is y"
        );

        let fixed = StateProvider::Rotated {
            source: Box::new(StateProvider::Simple(A)),
            direction: Some(Direction::West),
            rotations,
        };
        assert_eq!(assert_draws(&fixed, &mut volume, |_| {}).0, A.0 - 8);
    }

    #[test]
    fn random_block_draws_one_int_and_declines_when_empty() {
        let mut volume = BoxRegion::arena_with([((4, 70, -9), C)]);
        let provider = StateProvider::RandomBlock(vec![A, B]);
        let state = assert_draws(&provider, &mut volume, |replay| {
            replay.next_i32_bound(2);
        });
        assert_eq!(state, [A, B][rng().next_i32_bound(2) as usize]);

        let empty = StateProvider::RandomBlock(Vec::new());
        assert_eq!(assert_draws(&empty, &mut volume, |_| {}), C);
    }

    #[test]
    fn copy_properties_reads_the_block_that_is_there() {
        let mut volume = laid_out();
        volume.seed(BlockPos::new(ORIGIN.x, ORIGIN.y, ORIGIN.z), B);
        let provider = StateProvider::CopyProperties(Box::new(StateProvider::Simple(A)));
        assert_eq!(
            assert_draws(&provider, &mut volume, |_| {}),
            B,
            "A and B are one block, so every digit is copied"
        );
    }

    fn noise(base_octave: i32, seed: u64) -> SharedNoise {
        Arc::new(normal::create_parity(
            base_octave,
            &[1.0],
            &mut LegacyRandom::new(seed),
        ))
    }

    #[test]
    fn the_noise_providers_draw_nothing() {
        let mut volume = BoxRegion::arena();
        let states = vec![A, B, C];
        let provider = StateProvider::Noise {
            noise: noise(0, 2345),
            scale: 0.020_833_334,
            states: states.clone(),
        };
        let picked = assert_draws(&provider, &mut volume, |_| {});
        assert!(states.contains(&picked));

        let dual = StateProvider::DualNoise {
            slow_noise: noise(-10, 2345),
            slow_scale: 1.0,
            variety_min: 1,
            variety_max: 3,
            noise: noise(-3, 2345),
            scale: 1.0,
            states,
        };
        let picked_dual = assert_draws(&dual, &mut volume, |_| {});
        assert!([A, B, C].contains(&picked_dual));
    }

    #[test]
    fn noise_threshold_spends_one_draw_below_and_two_above() {
        let mut volume = BoxRegion::arena();
        let below = StateProvider::NoiseThreshold {
            noise: noise(0, 2345),
            scale: 1.0,
            threshold: 1.0,
            high_chance: 1.0,
            default_state: AIR,
            low_states: vec![A, B],
            high_states: vec![C],
        };
        let state = assert_draws(&below, &mut volume, |replay| {
            replay.next_i32_bound(2);
        });
        assert_eq!(state, [A, B][rng().next_i32_bound(2) as usize]);

        let above = StateProvider::NoiseThreshold {
            noise: noise(0, 2345),
            scale: 1.0,
            threshold: -1.0,
            high_chance: 1.0,
            default_state: AIR,
            low_states: vec![A],
            high_states: vec![B, C],
        };
        let high = assert_draws(&above, &mut volume, |replay| {
            replay.next_f32();
            replay.next_i32_bound(2);
        });
        let mut expect = rng();
        expect.next_f32();
        assert_eq!(high, [B, C][expect.next_i32_bound(2) as usize]);

        let default = StateProvider::NoiseThreshold {
            noise: noise(0, 2345),
            scale: 1.0,
            threshold: -1.0,
            high_chance: 0.0,
            default_state: C,
            low_states: vec![A],
            high_states: vec![B],
        };
        let state = assert_draws(&default, &mut volume, |replay| {
            replay.next_f32();
        });
        assert_eq!(state, C);
    }
}
