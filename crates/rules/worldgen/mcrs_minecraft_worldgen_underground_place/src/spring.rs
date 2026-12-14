use glam::IVec3;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_scheduled_tick::{PendingTick, TickUrgency};
use mcrs_minecraft_worldgen_feature::placer::{StateMask, WorldGenVolume};
use mcrs_voxel::BlockPos;

const SIDES: [IVec3; 5] = [
    IVec3::new(-1, 0, 0),
    IVec3::new(1, 0, 0),
    IVec3::new(0, 0, -1),
    IVec3::new(0, 0, 1),
    IVec3::new(0, -1, 0),
];

#[derive(Clone, Debug)]
pub struct CompiledSpring {
    pub state: VoxelId,
    pub requires_block_below: bool,
    pub rock_count: i32,
    pub hole_count: i32,
    pub valid_blocks: StateMask,
}

pub fn place_spring<W: WorldGenVolume>(
    config: &CompiledSpring,
    volume: &mut W,
    _rng: &mut WorldgenRandom,
    at: BlockPos,
) -> bool {
    if !volume.holds(&config.valid_blocks, at + IVec3::Y) {
        return false;
    }
    if config.requires_block_below && !volume.holds(&config.valid_blocks, at + IVec3::NEG_Y) {
        return false;
    }
    let current = volume.get(at);
    if !volume.world().air_states.contains(current.0 as usize)
        && !config.valid_blocks.contains(current.0 as usize)
    {
        return false;
    }

    let count = |volume: &mut W, mask: &StateMask| {
        SIDES
            .iter()
            .filter(|side| volume.holds(mask, at + **side))
            .count() as i32
    };
    if count(volume, &config.valid_blocks) != config.rock_count
        || SIDES
            .iter()
            .filter(|side| volume.is_air(at + **side))
            .count() as i32
            != config.hole_count
    {
        return false;
    }
    volume.set(at, config.state);
    let world = volume.world();
    let fluid = if world.water_fluid.contains(config.state.0 as usize) {
        Some(Fluid::Water)
    } else if world.lava_fluid.contains(config.state.0 as usize) {
        Some(Fluid::Lava)
    } else {
        None
    };
    if let Some(fluid) = fluid {
        volume.schedule(PendingTick::Fluid {
            pos: at,
            fluid,
            delay: 0,
            priority: TickUrgency::Normal,
        });
    }
    true
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::mask_of;

    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_worldgen_fixtures::FakeVolume;

    const STONE: VoxelId = VoxelId(1);
    const LAVA: VoxelId = VoxelId(2);
    const ORIGIN: BlockPos = BlockPos::new(0, 40, 0);

    fn config(rock_count: i32, hole_count: i32) -> CompiledSpring {
        CompiledSpring {
            state: LAVA,
            requires_block_below: true,
            rock_count,
            hole_count,
            valid_blocks: mask_of([STONE]),
        }
    }

    fn encased() -> FakeVolume {
        let mut volume = FakeVolume::default();
        for side in SIDES {
            let pos = ORIGIN + side;
            volume.blocks.insert((pos.x, pos.y, pos.z), STONE);
        }
        let above = ORIGIN + IVec3::Y;
        volume.blocks.insert((above.x, above.y, above.z), STONE);
        volume
    }

    #[test]
    fn requires_block_below_gates_before_the_counts() {
        let mut volume = encased();
        let below = ORIGIN + IVec3::NEG_Y;
        volume.blocks.remove(&(below.x, below.y, below.z));
        assert!(!place_spring(
            &config(4, 1),
            &mut volume,
            &mut WorldgenRandom::new(1),
            ORIGIN
        ));
        let mut open = config(4, 1);
        open.requires_block_below = false;
        assert!(place_spring(
            &open,
            &mut volume,
            &mut WorldgenRandom::new(1),
            ORIGIN
        ));
    }

    #[test]
    fn draws_nothing() {
        let mut volume = encased();
        let mut rng = WorldgenRandom::new(0x5eed);
        let before = rng.clone();
        place_spring(&config(5, 0), &mut volume, &mut rng, ORIGIN);
        assert_eq!(rng, before, "a spring spends no draw");
    }

    #[test]
    fn a_placed_spring_asks_for_a_tick_of_its_fluid_at_once() {
        let mut volume = encased();
        volume.world.lava_fluid = mask_of([LAVA]);
        assert!(place_spring(
            &config(5, 0),
            &mut volume,
            &mut WorldgenRandom::new(1),
            ORIGIN
        ));
        assert_eq!(
            volume.ticks,
            [PendingTick::Fluid {
                pos: ORIGIN,
                fluid: Fluid::Lava,
                delay: 0,
                priority: TickUrgency::Normal,
            }]
        );
    }
}
