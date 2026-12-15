use glam::IVec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_scheduled_tick::{PendingTick, TickUrgency};
use mcrs_minecraft_worldgen_feature::placer::{Site, StateMask, WorldGenVolume};
use mcrs_voxel::{BlockPos, BlockStateId};

use std::sync::Arc;

use mcrs_minecraft_worldgen_tree_place::mossy_carpet::{CarpetShape, MossyCarpetStates, WallSide};
use mcrs_minecraft_worldgen_tree_place::provider::StateProvider;
use mcrs_minecraft_worldgen_tree_place::tables::{BlockTables, DoubleHalf};

#[derive(Clone, Debug)]
pub struct CompiledSimpleBlock {
    pub to_place: StateProvider,
    pub tables: Arc<BlockTables>,
    pub schedule_tick: bool,
}

pub fn place_simple_block<W: WorldGenVolume>(
    cfg: &CompiledSimpleBlock,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    if !place_state(cfg, site, at) {
        return false;
    }
    if cfg.schedule_tick {
        let placed = site.get(at);
        if let Some(block) = BlockStateId::checked(placed.0, site.states.state_count.0) {
            site.schedule(PendingTick::Block {
                pos: at,
                block,
                delay: 1,
                priority: TickUrgency::Normal,
            });
        }
    }
    true
}

fn place_state<W: WorldGenVolume>(
    cfg: &CompiledSimpleBlock,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    let Some(state) = cfg.to_place.optional_state(site, at) else {
        return false;
    };
    if !site.would_survive(state, at) {
        return false;
    }

    let Some(halves) = cfg.tables.double_plants.get(&state.0) else {
        match cfg
            .tables
            .mossy_carpet
            .as_ref()
            .filter(|carpet| carpet.holds(state))
        {
            Some(carpet) => place_mossy_carpet(carpet, site, at),
            None => site.set(at, state),
        }
        return true;
    };

    let above = at + IVec3::Y;
    let above_state = site.get(above);
    let current = site.get(at);
    if !site.states.air_states.contains(above_state.0 as usize)
        && (site.states.fluid_state_of(state) != site.states.fluid_state_of(above_state)
            || !site.states.replaceable.contains(above_state.0 as usize))
    {
        return false;
    }

    let lower_wet = site.states.water_fluid.contains(current.0 as usize);
    let upper_wet = site.states.water_fluid.contains(above_state.0 as usize);
    site.set(at, halves.half(DoubleHalf::Lower, lower_wet));
    site.set(above, halves.half(DoubleHalf::Upper, upper_wet));
    true
}

fn position_seed(pos: BlockPos) -> i64 {
    let seed = i64::from(pos.x).wrapping_mul(3_129_871)
        ^ i64::from(pos.z).wrapping_mul(116_129_781)
        ^ i64::from(pos.y);
    let seed = seed
        .wrapping_mul(seed)
        .wrapping_mul(42_317_861)
        .wrapping_add(seed.wrapping_mul(11));
    seed >> 16
}

fn can_attach<W: WorldGenVolume>(
    site: &mut Site<'_, W>,
    attaches: &StateMask,
    pos: BlockPos,
    direction: Direction,
) -> bool {
    site.holds(attaches, pos + direction.normal())
}

fn updated<W: WorldGenVolume>(
    states: &MossyCarpetStates,
    site: &mut Site<'_, W>,
    mut shape: CarpetShape,
    pos: BlockPos,
) -> CarpetShape {
    let mut above = None;
    let mut below = None;

    let base = shape.base;
    let faces = Direction::HORIZONTAL.into_iter().zip(&states.attaches);
    for (face, (slot, (direction, attaches))) in shape.sides.iter_mut().zip(faces).enumerate() {
        let mut side = if can_attach(site, attaches, pos, direction) {
            WallSide::Low
        } else {
            WallSide::None
        };

        if side == WallSide::Low {
            let up = *above.get_or_insert_with(|| states.shape(site.get(pos + IVec3::Y)));
            if let Some(up) = up
                && up
                    .sides
                    .get(face)
                    .is_some_and(|side| *side != WallSide::None)
                && !up.base
            {
                side = WallSide::Tall;
            }

            if !base {
                let down = *below.get_or_insert_with(|| states.shape(site.get(pos - IVec3::Y)));
                if let Some(down) = down
                    && down.sides.get(face) == Some(&WallSide::None)
                {
                    side = WallSide::None;
                }
            }
        }

        *slot = side;
    }
    shape
}

fn topper<W: WorldGenVolume>(
    states: &MossyCarpetStates,
    site: &mut Site<'_, W>,
    pos: BlockPos,
    mut side_survives: impl FnMut() -> bool,
) -> Option<CarpetShape> {
    let above = pos + IVec3::Y;
    let previous = site.get(above);
    let previous_shape = states.shape(previous);
    let carpet_above = previous_shape.is_some();

    let takes_a_topper = !previous_shape.is_some_and(|shape| shape.base)
        && (carpet_above || site.states.replaceable.contains(previous.0 as usize));
    if !takes_a_topper {
        return None;
    }

    let mut shape = updated(states, site, CarpetShape::default(), above);
    for side in &mut shape.sides {
        if *side != WallSide::None && !side_survives() {
            *side = WallSide::None;
        }
    }

    (shape.has_faces() && states.state(shape) != previous).then_some(shape)
}

fn place_mossy_carpet<W: WorldGenVolume>(
    states: &MossyCarpetStates,
    site: &mut Site<'_, W>,
    at: BlockPos,
) {
    let base = CarpetShape {
        base: true,
        ..CarpetShape::default()
    };
    let placed = updated(states, site, base, at);
    site.set(at, states.state(placed));

    let mut rng = WorldgenRandom::new((states.world_seed ^ position_seed(at)) as u64);
    let Some(topper) = topper(states, site, at, || rng.next_bool()) else {
        return;
    };
    site.set(at + IVec3::Y, states.state(topper));
    let settled = updated(states, site, placed, at);
    site.set(at, states.state(settled));
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_random::Random;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;
    use mcrs_minecraft_worldgen_fixtures::AIR;
    use mcrs_minecraft_worldgen_tree_place::tables::DoublePlant;

    const FLOWER: VoxelId = VoxelId(5);
    const TALL_LOWER: VoxelId = VoxelId(6);
    const TALL_UPPER: VoxelId = VoxelId(7);
    const TALL_WET_LOWER: VoxelId = VoxelId(8);
    const TALL_WET_UPPER: VoxelId = VoxelId(9);
    const WATER: VoxelId = VoxelId(10);
    const STONE: VoxelId = VoxelId(11);
    const FLOWING: VoxelId = VoxelId(12);
    const TALL: VoxelId = TALL_LOWER;

    const AT: BlockPos = BlockPos::new(3, 70, -4);

    fn pond(mut volume: BoxRegion) -> BoxRegion {
        volume.world.replaceable = mask_of([AIR, WATER, FLOWING]);
        volume.world.water_fluid = mask_of([WATER, TALL_WET_LOWER, TALL_WET_UPPER, FLOWING]);
        let mut fluid_states = vec![0; 13];
        for source in [WATER, TALL_WET_LOWER, TALL_WET_UPPER] {
            fluid_states[usize::from(source.0)] = 1;
        }
        fluid_states[usize::from(FLOWING.0)] = 2;
        volume.world.fluid_states = fluid_states.into();
        volume
    }

    fn config(to_place: StateProvider) -> CompiledSimpleBlock {
        CompiledSimpleBlock {
            to_place,
            schedule_tick: false,
            tables: Arc::new(BlockTables {
                double_plants: [TALL, TALL_WET_LOWER]
                    .into_iter()
                    .map(|state| {
                        (
                            state.0,
                            DoublePlant {
                                lower: TALL_LOWER,
                                upper: TALL_UPPER,
                                waterlogged: Some((TALL_WET_LOWER, TALL_WET_UPPER)),
                            },
                        )
                    })
                    .collect(),
                ..BlockTables::default()
            }),
        }
    }

    fn place(
        cfg: &CompiledSimpleBlock,
        volume: &mut BoxRegion,
        rng: &mut WorldgenRandom,
        at: BlockPos,
    ) -> bool {
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume,
            states: &world,
            denied: &mut denied,
            rng,
        };
        place_simple_block(cfg, &mut site, at)
    }

    #[test]
    fn a_plain_state_is_one_write_and_the_providers_own_draws() {
        let cfg = config(StateProvider::Weighted(vec![(FLOWER, 1)]));
        let mut volume = pond(BoxRegion::arena());
        let mut rng = WorldgenRandom::new(77);

        assert!(place(&cfg, &mut volume, &mut rng, AT));

        let mut replay = WorldgenRandom::new(77);
        replay.next_i32_bound(1);
        assert_eq!(rng, replay, "only the provider draws");
        assert_eq!(volume.written(), vec![((AT.x, AT.y, AT.z), FLOWER)]);
    }

    #[test]
    fn a_double_plant_takes_the_cell_above_it_too() {
        let cfg = config(StateProvider::Simple(TALL));
        let mut volume = pond(BoxRegion::arena());
        let mut rng = WorldgenRandom::new(1);
        let before = rng.clone();

        assert!(place(&cfg, &mut volume, &mut rng, AT));

        assert_eq!(rng, before, "a simple provider draws nothing");
        assert_eq!(
            volume.written(),
            vec![
                ((AT.x, AT.y, AT.z), TALL_LOWER),
                ((AT.x, AT.y + 1, AT.z), TALL_UPPER),
            ]
        );
    }

    #[test]
    fn a_double_plant_in_water_waterlogs_both_halves() {
        let cfg = config(StateProvider::Simple(TALL_WET_LOWER));
        let mut volume = pond(BoxRegion::arena_with([
            ((AT.x, AT.y, AT.z), WATER),
            ((AT.x, AT.y + 1, AT.z), WATER),
        ]));
        let mut rng = WorldgenRandom::new(1);

        assert!(place(&cfg, &mut volume, &mut rng, AT));
        assert_eq!(
            volume.written(),
            vec![
                ((AT.x, AT.y, AT.z), TALL_WET_LOWER),
                ((AT.x, AT.y + 1, AT.z), TALL_WET_UPPER),
            ]
        );
    }

    #[test]
    fn a_dry_double_plant_in_flowing_water_waterlogs_only_the_half_in_water() {
        let cfg = config(StateProvider::Simple(TALL));
        let mut volume = pond(BoxRegion::arena_with([((AT.x, AT.y, AT.z), FLOWING)]));
        let mut rng = WorldgenRandom::new(1);

        assert!(place(&cfg, &mut volume, &mut rng, AT));
        assert_eq!(
            volume.written(),
            vec![
                ((AT.x, AT.y, AT.z), TALL_WET_LOWER),
                ((AT.x, AT.y + 1, AT.z), TALL_UPPER),
            ]
        );
    }

    #[test]
    fn a_double_plant_is_refused_under_a_solid_block_or_a_foreign_fluid() {
        for (placed, above) in [(TALL, STONE), (TALL, WATER), (TALL_WET_LOWER, FLOWING)] {
            let cfg = config(StateProvider::Simple(placed));
            let mut volume = pond(BoxRegion::arena_with([((AT.x, AT.y + 1, AT.z), above)]));
            let mut rng = WorldgenRandom::new(1);

            assert!(!place(&cfg, &mut volume, &mut rng, AT));
            assert!(volume.written().is_empty());
        }
    }

    #[test]
    fn an_empty_provider_places_nothing_and_keeps_its_draw() {
        let cfg = config(StateProvider::Weighted(Vec::new()));
        let mut volume = pond(BoxRegion::arena());
        let mut rng = WorldgenRandom::new(5);
        let before = rng.clone();

        assert!(!place(&cfg, &mut volume, &mut rng, AT));
        assert_eq!(rng, before, "an empty weighted list draws nothing");
        assert!(volume.written().is_empty());
    }
}

#[cfg(test)]
mod carpet_tests {
    use super::*;
    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_worldgen_feature::placer::StateMask;
    use mcrs_minecraft_worldgen_feature::placer::{
        BoxRegion, DeniedAccesses, WorldStates, mask_of,
    };
    use mcrs_minecraft_worldgen_tree_place::mossy_carpet::{CarpetShape, SHAPE_COUNT, WallSide};
    use rustc_hash::FxHashMap as HashMap;
    use std::sync::Arc;

    const ORIGIN: BlockPos = BlockPos::new(0, 0, 0);
    const AIR: VoxelId = VoxelId(0);
    const STONE: VoxelId = VoxelId(1);
    const CARPET_BASE: u16 = 100;

    fn states(attaching: &[VoxelId]) -> MossyCarpetStates {
        let mut by_shape = [AIR; SHAPE_COUNT];
        let mut by_state = HashMap::default();
        for base in [false, true] {
            for code in 0..81 {
                let sides =
                    [code / 27, code / 9 % 3, code / 3 % 3, code % 3].map(|value| match value {
                        0 => WallSide::None,
                        1 => WallSide::Low,
                        _ => WallSide::Tall,
                    });
                let shape = CarpetShape { base, sides };
                let id = VoxelId(CARPET_BASE + shape.index() as u16);
                by_shape[shape.index()] = id;
                by_state.insert(id.0, shape);
            }
        }
        let attach: StateMask = mask_of(attaching.iter().map(|id| id.0));
        MossyCarpetStates {
            by_shape,
            by_state,
            attaches: [
                Arc::clone(&attach),
                Arc::clone(&attach),
                Arc::clone(&attach),
                attach,
            ],
            air: AIR,
            world_seed: 42,
        }
    }

    fn volume() -> BoxRegion {
        let mut volume = BoxRegion::new(BlockPos::new(-4, -4, -4), BlockPos::new(4, 4, 4), AIR);
        volume.world = WorldStates {
            air_states: mask_of([AIR]),
            replaceable: mask_of([AIR]),
            ..WorldStates::default()
        };
        volume
    }

    fn carpet(states: &MossyCarpetStates, volume: &mut BoxRegion, at: BlockPos) {
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = WorldgenRandom::new(0);
        let mut site = Site {
            volume,
            states: &world,
            denied: &mut denied,
            rng: &mut rng,
        };
        place_mossy_carpet(states, &mut site, at);
    }

    #[test]
    fn a_carpet_with_no_wall_beside_it_keeps_every_side_none() {
        let states = states(&[STONE]);
        let mut volume = volume();
        carpet(&states, &mut volume, ORIGIN);

        let shape = states
            .shape(volume.voxel_in_area(ORIGIN))
            .expect("a carpet");
        assert!(shape.base);
        assert_eq!(shape.sides, [WallSide::None; 4]);
        assert_eq!(
            volume.voxel_in_area(ORIGIN + IVec3::Y),
            AIR,
            "no side to climb means no topper"
        );
    }

    #[test]
    fn a_wall_to_the_north_grows_that_side_on_the_base() {
        let states = states(&[STONE]);
        let mut volume = volume();
        volume.seed(ORIGIN + Direction::North.normal(), STONE);

        carpet(&states, &mut volume, ORIGIN);
        let shape = states
            .shape(volume.voxel_in_area(ORIGIN))
            .expect("a carpet");
        assert!(shape.base);
        assert_ne!(
            shape.sides[0],
            WallSide::None,
            "the north side climbs the wall"
        );
        assert_eq!(shape.sides[1..], [WallSide::None; 3]);
    }

    #[test]
    fn the_topper_only_grows_where_the_wall_reaches_above_the_carpet() {
        let states = states(&[STONE]);
        let mut short = volume();
        short.seed(ORIGIN + Direction::North.normal(), STONE);
        carpet(&states, &mut short, ORIGIN);
        assert_eq!(
            short.voxel_in_area(ORIGIN + IVec3::Y),
            AIR,
            "nothing for a topper to hold"
        );

        let mut tall = volume();
        tall.seed(ORIGIN + Direction::North.normal(), STONE);
        tall.seed(ORIGIN + Direction::North.normal() + IVec3::Y, STONE);
        carpet(&states, &mut tall, ORIGIN);
        let topper = states.shape(tall.voxel_in_area(ORIGIN + IVec3::Y));
        assert!(
            topper.is_some_and(|shape| !shape.base),
            "the topper is a sideways layer, never a base"
        );
    }

    #[test]
    fn every_shape_round_trips_through_its_state() {
        let states = states(&[]);
        for (state, shape) in &states.by_state {
            assert_eq!(states.state(*shape).0, *state);
        }
        assert_eq!(states.by_state.len(), SHAPE_COUNT);
    }
}
