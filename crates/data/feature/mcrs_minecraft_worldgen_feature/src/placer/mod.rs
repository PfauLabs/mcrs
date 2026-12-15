use std::ops::Range;
use std::sync::Arc;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_random::Random;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_scheduled_tick::{Kinds, ScheduleTicks};
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_volume::{BlockEntityVolumeMut, BlockVolumeMut, Denied, HeightVolume};

use mcrs_minecraft_block_entity::GeneratedBlockEntity;

#[cfg(any(test, feature = "test-support"))]
mod box_region;
mod decoration;
mod denied_accesses;
mod modifier;
mod predicate;
mod reach;
mod site;
mod states;
mod survive;

#[cfg(any(test, feature = "test-support"))]
pub use box_region::{BoxRegion, with_site};
pub use decoration::ColumnDecoration;
pub use denied_accesses::{AccessKind, DeniedAccess, DeniedAccesses};
pub use modifier::Modifier;
pub use predicate::{Predicate, Rule, mask_of, single_state};
pub use reach::Reach;
pub use site::Site;
pub use states::{BlockLayout, PropertyLayout, StateCount, WorldStates, with_digit};
pub use survive::{SurviveFamily, SurviveRule, SurviveRules, family_of};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenerationKinds;

impl Kinds for GenerationKinds {
    type Block = BlockStateId;
    type Fluid = Fluid;
}

pub trait WorldGenVolume:
    BlockVolumeMut
    + HeightVolume
    + ScheduleTicks<GenerationKinds>
    + BlockEntityVolumeMut<BlockEntity = GeneratedBlockEntity>
{
    fn reach(&self, p: BlockPos) -> Reach {
        Reach::of(self.bounds(), p)
    }

    fn voxel_in_area(&self, p: BlockPos) -> VoxelId {
        self.block(p)
            .map_or(VoxelId::default(), |state| VoxelId(state.number()))
    }

    fn write(&mut self, p: BlockPos, state: BlockStateId) -> Result<(), Denied> {
        self.set_block(p, state).map(drop)
    }

    fn reaches_height(
        &self,
        kind: HeightmapName,
        xs: Range<i32>,
        zs: Range<i32>,
        floor: i32,
        refused: impl FnMut(BlockPos, Denied),
    ) -> bool {
        scan_height_at_least(self, kind, xs, zs, floor, refused)
    }

    fn biome(&mut self, p: BlockPos) -> u8;

    fn extent(&self) -> HeightContext;

    fn survives(&self, state: VoxelId, p: BlockPos, get: impl FnMut(BlockPos) -> VoxelId) -> bool;
}

pub fn column_height<W: WorldGenVolume + ?Sized>(
    volume: &W,
    kind: HeightmapName,
    x: i32,
    z: i32,
    mut refused: impl FnMut(BlockPos, Denied),
) -> i32 {
    let min_y = volume.extent().min_y;
    let at = BlockPos::new(x, min_y, z);
    if volume.reach(at) == Reach::OutsideArea {
        refused(at, Denied::Outside);
        return min_y;
    }
    match volume.heightmap(kind, x, z) {
        Ok(height) => height,
        Err(why) => {
            refused(at, Denied::from(why));
            min_y
        }
    }
}

pub fn scan_height_at_least<W: WorldGenVolume + ?Sized>(
    volume: &W,
    kind: HeightmapName,
    xs: Range<i32>,
    zs: Range<i32>,
    floor: i32,
    mut refused: impl FnMut(BlockPos, Denied),
) -> bool {
    xs.into_iter().any(|x| {
        zs.clone()
            .any(|z| column_height(volume, kind, x, z, &mut refused) >= floor)
    })
}

pub type StateMask = Arc<FixedBitSet>;

pub type BiomeMask = Arc<FixedBitSet>;

#[derive(Debug, Default)]
pub struct PlacerBuffers {
    pending: Vec<(BlockPos, usize)>,
    outputs: Vec<BlockPos>,
}

#[derive(Debug, Default)]
pub struct OreBuffers {
    pub spheres: Vec<[f64; 4]>,
    pub column_min_y: Vec<i32>,
    pub column_max_y: Vec<i32>,
}

#[derive(Debug, Default)]
pub struct FeatureBuffers {
    pub placer: PlacerBuffers,
    pub nested: Vec<PlacerBuffers>,
    pub ore: OreBuffers,
    pub slots: Vec<usize>,
    pub present: Vec<FixedBitSet>,
}

pub fn place<W: WorldGenVolume, R: Random>(
    modifiers: &[Modifier],
    site: &mut Site<'_, W, R>,
    scratch: &mut PlacerBuffers,
    origin: BlockPos,
    carries: &impl Fn(u8) -> bool,
    mut generate: impl FnMut(&mut Site<'_, W, R>, BlockPos) -> bool,
) -> bool {
    if modifiers.is_empty() {
        return generate(site, origin);
    }

    scratch.pending.clear();
    scratch.pending.push((origin, 0));

    let mut placed_any = false;
    while let Some((pos, index)) = scratch.pending.pop() {
        let Some(modifier) = modifiers.get(index) else {
            continue;
        };
        modifier.apply(site, pos, carries, &mut scratch.outputs);
        let next = index + 1;
        if next < modifiers.len() {
            scratch
                .pending
                .extend(scratch.outputs.iter().rev().map(|&at| (at, next)));
        } else {
            for &at in &scratch.outputs {
                placed_any |= generate(site, at);
            }
        }
        scratch.outputs.clear();
    }
    placed_any
}

pub struct FeatureRow<'a, N> {
    pub step: usize,
    pub features: &'a [N],
    pub present: &'a FixedBitSet,
}

pub fn decorate<'a, N: 'a, W: WorldGenVolume>(
    rows: impl IntoIterator<Item = FeatureRow<'a, N>>,
    placement: impl Fn(&N) -> &[Modifier],
    carries: impl Fn(u8, usize, usize) -> bool,
    column: &mut ColumnDecoration<'_, W>,
    scratch: &mut PlacerBuffers,
    mut generate: impl FnMut((usize, usize), &N, &mut Site<'_, W>, BlockPos) -> bool,
    mut report: impl FnMut((usize, usize), &N, DeniedAccess, u32),
) {
    let origin = column.origin;
    for FeatureRow {
        step,
        features,
        present,
    } in rows
    {
        for (index, node) in features
            .iter()
            .enumerate()
            .filter(|(index, _)| present.contains(*index))
        {
            let mut rng = column.feature_rng(step, index);
            let mut denied = DeniedAccesses::default();
            let mut site = column.site(&mut denied, &mut rng);
            let carry = |biome: u8| carries(biome, step, index);
            place(
                placement(node),
                &mut site,
                scratch,
                origin,
                &carry,
                |site, at| generate((step, index), node, site, at),
            );
            if let Some(first) = denied.first() {
                report((step, index), node, first, denied.count());
            }
        }
    }
}

pub fn set_held(
    held: &mut Vec<GeneratedBlockEntity>,
    at: BlockPos,
    entity: GeneratedBlockEntity,
) -> Option<GeneratedBlockEntity> {
    if let Some(slot) = held.iter_mut().find(|held| held.position() == at) {
        Some(std::mem::replace(slot, entity))
    } else {
        held.push(entity);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::placement::VerticalDirection;
    use glam::IVec3;
    use mcrs_minecraft_block_predicate::provider::UnitFloat;
    use mcrs_minecraft_codec::{Bounded, NonEmpty};
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_value_provider::{BoundedIntProvider, IntProvider};
    use mcrs_voxel::BoundingBox;

    const AIR: VoxelId = VoxelId(0);
    const STONE: VoxelId = VoxelId(1);

    fn stub() -> BoxRegion {
        let mut volume = BoxRegion::new(
            BlockPos::new(-16, -64, -16),
            BlockPos::new(47, 319, 63),
            AIR,
        )
        .floor(64, STONE)
        .with_height(|_, _, _, _| 65);
        volume.biome = 7;
        volume.world.air_states = mask_of([AIR.0]);
        volume
    }

    fn site<'a>(
        volume: &'a mut BoxRegion,
        states: &'a WorldStates,
        denied: &'a mut DeniedAccesses,
        rng: &'a mut WorldgenRandom,
    ) -> Site<'a, BoxRegion> {
        Site {
            volume,
            states,
            denied,
            rng,
        }
    }

    fn always(_: u8) -> bool {
        true
    }

    fn run(modifiers: &[Modifier], origin: BlockPos, seed: u64) -> (Vec<BlockPos>, WorldgenRandom) {
        let mut volume = stub();
        let mut scratch = PlacerBuffers::default();
        let mut rng = WorldgenRandom::new(seed);
        let mut hits = Vec::new();
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        place(
            modifiers,
            &mut site(&mut volume, &world, &mut denied, &mut rng),
            &mut scratch,
            origin,
            &always,
            |_, at| {
                hits.push(at);
                true
            },
        );
        (hits, rng)
    }

    const ORIGIN: BlockPos = BlockPos::new(16, 0, 32);

    #[test]
    fn outputs_are_consumed_depth_first_in_emission_order() {
        let modifiers = vec![
            Modifier::Count {
                count: BoundedIntProvider(IntProvider::Constant(3)),
            },
            Modifier::Offset {
                x: BoundedIntProvider(IntProvider::uniform(0, 15)),
                y: BoundedIntProvider(IntProvider::Constant(0)),
                z: BoundedIntProvider(IntProvider::Constant(0)),
            },
        ];
        let (hits, rng) = run(&modifiers, ORIGIN, 42);

        let mut replay = WorldgenRandom::new(42);
        let expected: Vec<BlockPos> = (0..3)
            .map(|_| {
                BlockPos::new(
                    ORIGIN.x + IntProvider::uniform(0, 15).sample(&mut replay),
                    0,
                    ORIGIN.z,
                )
            })
            .collect();
        assert_eq!(rng, replay, "three offset draws and nothing else");
        assert_eq!(hits, expected);
    }

    #[test]
    fn a_filter_after_a_count_interleaves_one_branch_at_a_time() {
        let modifiers = vec![
            Modifier::Count {
                count: BoundedIntProvider(IntProvider::Constant(2)),
            },
            Modifier::RandomChance {
                chance: UnitFloat(0.5),
            },
            Modifier::Offset {
                x: BoundedIntProvider(IntProvider::uniform(0, 7)),
                y: BoundedIntProvider(IntProvider::Constant(0)),
                z: BoundedIntProvider(IntProvider::Constant(0)),
            },
        ];
        let (hits, rng) = run(&modifiers, ORIGIN, 9);

        let mut replay = WorldgenRandom::new(9);
        let mut expected = Vec::new();
        for _ in 0..2 {
            if replay.next_f32() < 0.5 {
                let x = IntProvider::uniform(0, 7).sample(&mut replay);
                expected.push(BlockPos::new(ORIGIN.x + x, 0, ORIGIN.z));
            }
        }
        assert_eq!(rng, replay);
        assert_eq!(hits, expected);
    }

    #[test]
    fn in_square_draws_two_bounded_ints() {
        let (hits, rng) = run(&[Modifier::InSquare {}], ORIGIN, 7);
        let mut replay = WorldgenRandom::new(7);
        let x = replay.next_i32_bound(16) + ORIGIN.x;
        let z = replay.next_i32_bound(16) + ORIGIN.z;
        assert_eq!(rng, replay);
        assert_eq!(hits, vec![BlockPos::new(x, 0, z)]);
    }

    #[test]
    fn cuboid_samples_the_height_before_the_two_widths() {
        let modifiers = vec![Modifier::Cuboid {
            xz_size: BoundedIntProvider(IntProvider::uniform(1, 3)),
            y_size: BoundedIntProvider(IntProvider::uniform(1, 3)),
            include_edges: true,
            include_interior: true,
        }];
        let (hits, rng) = run(&modifiers, ORIGIN, 11);

        let mut replay = WorldgenRandom::new(11);
        let height = IntProvider::uniform(1, 3).sample(&mut replay);
        let width = IntProvider::uniform(1, 3).sample(&mut replay);
        let length = IntProvider::uniform(1, 3).sample(&mut replay);
        assert_eq!(rng, replay);
        assert_eq!(hits.len() as i32, width * height * length);
        assert_eq!(hits[0], ORIGIN);
        assert_eq!(
            hits[1],
            ORIGIN + IVec3::new(0, 0, 1),
            "z is the innermost axis"
        );
    }

    #[test]
    fn a_cuboid_shell_drops_the_interior() {
        let modifiers = vec![Modifier::Cuboid {
            xz_size: BoundedIntProvider(IntProvider::Constant(3)),
            y_size: BoundedIntProvider(IntProvider::Constant(3)),
            include_edges: true,
            include_interior: false,
        }];
        let (hits, _) = run(&modifiers, ORIGIN, 1);
        assert_eq!(hits.len(), 26, "a 3x3x3 without its centre");
    }

    #[test]
    fn randomly_selected_spends_one_draw_then_its_choice() {
        let modifiers = vec![Modifier::RandomlySelected {
            placements: NonEmpty(vec![
                Modifier::InSquare {},
                Modifier::Offset {
                    x: BoundedIntProvider(IntProvider::Constant(1)),
                    y: BoundedIntProvider(IntProvider::Constant(2)),
                    z: BoundedIntProvider(IntProvider::Constant(3)),
                },
            ]),
        }];
        let (hits, rng) = run(&modifiers, ORIGIN, 21);

        let mut replay = WorldgenRandom::new(21);
        let expected = match replay.next_i32_bound(2) {
            0 => {
                let x = replay.next_i32_bound(16) + ORIGIN.x;
                let z = replay.next_i32_bound(16) + ORIGIN.z;
                BlockPos::new(x, 0, z)
            }
            _ => ORIGIN + IVec3::new(1, 2, 3),
        };
        assert_eq!(rng, replay);
        assert_eq!(hits, vec![expected]);
    }

    #[test]
    fn rarity_and_random_chance_each_spend_one_float() {
        for modifier in [
            Modifier::RarityFilter { chance: Bounded(4) },
            Modifier::RandomChance {
                chance: UnitFloat(0.25),
            },
        ] {
            let (_, rng) = run(&[modifier], ORIGIN, 1);
            let mut replay = WorldgenRandom::new(1);
            replay.next_f32();
            assert_eq!(rng, replay);
        }
    }

    #[test]
    fn environment_scan_walks_to_the_target_and_draws_nothing() {
        let modifiers = vec![Modifier::EnvironmentScan {
            direction_of_search: VerticalDirection::Down,
            target_condition: Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: mask_of([STONE.0]),
            },
            allowed_search_condition: None,
            max_steps: Bounded(32),
        }];
        let (hits, rng) = run(&modifiers, BlockPos::new(0, 70, 0), 4);
        assert_eq!(rng, WorldgenRandom::new(4));
        assert_eq!(hits, vec![BlockPos::new(0, 64, 0)]);
    }

    #[test]
    fn environment_scan_gives_up_once_the_search_condition_fails() {
        let modifiers = vec![Modifier::EnvironmentScan {
            direction_of_search: VerticalDirection::Down,
            target_condition: Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: StateMask::default(),
            },
            allowed_search_condition: Some(Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: mask_of([AIR.0]),
            }),
            max_steps: Bounded(32),
        }];
        let (hits, _) = run(&modifiers, BlockPos::new(0, 70, 0), 4);
        assert!(hits.is_empty());
    }

    #[test]
    fn the_biome_filter_asks_the_window_and_draws_nothing() {
        let mut volume = stub();
        let mut scratch = PlacerBuffers::default();
        let mut rng = WorldgenRandom::new(0);
        let mut hits = 0;
        let refuse = |biome: u8| biome != 7;
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        place(
            &[Modifier::Biome {}],
            &mut site(&mut volume, &world, &mut denied, &mut rng),
            &mut scratch,
            BlockPos::new(0, 0, 0),
            &refuse,
            |_, _| {
                hits += 1;
                true
            },
        );
        assert_eq!(hits, 0);
        assert_eq!(rng, WorldgenRandom::new(0));
    }

    #[test]
    fn count_on_every_layer_descends_and_stops_when_a_pass_finds_nothing() {
        let modifiers = vec![Modifier::CountOnEveryLayer {
            count: BoundedIntProvider(IntProvider::Constant(1)),
        }];
        let (hits, rng) = run(&modifiers, ORIGIN, 12);

        let mut replay = WorldgenRandom::new(12);
        let x = replay.next_i32_bound(16) + ORIGIN.x;
        let z = replay.next_i32_bound(16) + ORIGIN.z;
        replay.next_i32_bound(16);
        replay.next_i32_bound(16);
        assert_eq!(
            rng, replay,
            "one hit on layer 0, then a second pass that finds none"
        );
        assert_eq!(hits, vec![BlockPos::new(x, 65, z)]);
    }

    #[test]
    fn a_rule_test_draws_only_once_the_block_matched() {
        let rule = Rule::RandomStates {
            states: mask_of([STONE.0]),
            probability: 1.0,
        };
        let mut rng = WorldgenRandom::new(2);
        assert!(!rule.test(AIR, 0, &mut rng));
        assert_eq!(rng, WorldgenRandom::new(2), "no draw on a failed identity");
        assert!(rule.test(STONE, 0, &mut rng));
        let mut replay = WorldgenRandom::new(2);
        replay.next_f32();
        assert_eq!(rng, replay);
    }

    #[test]
    fn the_scratch_is_drained_and_reused() {
        let modifiers = vec![
            Modifier::Count {
                count: BoundedIntProvider(IntProvider::Constant(4)),
            },
            Modifier::InSquare {},
        ];
        let mut volume = stub();
        let mut scratch = PlacerBuffers::default();
        let mut rng = WorldgenRandom::new(13);
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        for _ in 0..8 {
            place(
                &modifiers,
                &mut site(&mut volume, &world, &mut denied, &mut rng),
                &mut scratch,
                BlockPos::new(0, 0, 0),
                &always,
                |_, _| true,
            );
        }
        assert!(scratch.pending.is_empty());
        assert!(scratch.outputs.is_empty());
        assert!(scratch.pending.capacity() <= 8, "no unbounded growth");
    }

    #[test]
    fn the_step_loop_seeds_each_object_from_the_decoration_seed() {
        let in_square = || vec![Modifier::InSquare {}];
        let steps = [vec![in_square(), in_square()], vec![in_square()]];
        let mut present = vec![FixedBitSet::with_capacity(2), FixedBitSet::with_capacity(1)];
        present[0].insert(1);
        present[1].insert(0);

        let walk = |ranges: &[Range<usize>]| {
            let mut volume = stub();
            let world = volume.world.clone();
            let mut scratch = PlacerBuffers::default();
            let mut hits = Vec::new();
            for range in ranges {
                let rows = steps.iter().zip(&present).enumerate();
                let rows = rows.skip(range.start).take(range.len());
                decorate(
                    rows.map(|(step, (row, present))| FeatureRow {
                        step,
                        features: row.as_slice(),
                        present,
                    }),
                    Vec::as_slice,
                    |_, _, _| true,
                    &mut ColumnDecoration {
                        volume: &mut volume,
                        states: &world,
                        origin: ORIGIN,
                        clip: BoundingBox {
                            min: ORIGIN,
                            max: ORIGIN + IVec3::new(15, 383, 15),
                        },
                        seed: 777,
                    },
                    &mut scratch,
                    |_, _, _, at| {
                        hits.push(at);
                        true
                    },
                    |_, _, _, _| {},
                );
            }
            hits
        };

        let expect = |seed: i64| {
            let mut rng = WorldgenRandom::new(seed as u64);
            let x = rng.next_i32_bound(16) + ORIGIN.x;
            let z = rng.next_i32_bound(16) + ORIGIN.z;
            BlockPos::new(x, 0, z)
        };
        let whole = walk(std::slice::from_ref(&(0..2)));
        assert_eq!(
            whole,
            vec![expect(777 + 1), expect(777 + 10_000)],
            "seed is decoration_seed + index + 10000 * step, and a skipped index shifts nothing"
        );
        assert_eq!(
            walk(&[0..1, 1..2]),
            whole,
            "a seed names its own step, so cutting the walk into rungs draws the same objects"
        );
    }
}
