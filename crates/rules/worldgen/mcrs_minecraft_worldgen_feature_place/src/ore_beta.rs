use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_trig::Sine;
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Clone, Debug)]
pub struct OreConfig {
    pub target: BlockStateId,
    pub state: BlockStateId,
    pub size: i32,
}

pub fn place_beta_ore<W: WorldGenVolume, R: Random>(
    config: &OreConfig,
    site: &mut Site<'_, W, R>,
    origin: BlockPos,
) {
    let (origin_x, origin_y, origin_z) = (origin.x, origin.y, origin.z);
    let size = config.size;

    let f = site.rng.next_f32() * std::f32::consts::PI;

    let d0 =
        f64::from(origin_x) + 8.0 + f64::from(Sine::Beta.sin(f64::from(f)) * size as f32 / 8.0);
    let d1 =
        f64::from(origin_x) + 8.0 - f64::from(Sine::Beta.sin(f64::from(f)) * size as f32 / 8.0);
    let d2 =
        f64::from(origin_z) + 8.0 + f64::from(Sine::Beta.cos(f64::from(f)) * size as f32 / 8.0);
    let d3 =
        f64::from(origin_z) + 8.0 - f64::from(Sine::Beta.cos(f64::from(f)) * size as f32 / 8.0);
    let d4 = f64::from(origin_y) + f64::from(site.rng.next_i32_bound(3)) + 2.0;
    let d5 = f64::from(origin_y) + f64::from(site.rng.next_i32_bound(3)) + 2.0;

    for l in 0..=size {
        let d6 = d0 + (d1 - d0) * f64::from(l) / f64::from(size);
        let d7 = d4 + (d5 - d4) * f64::from(l) / f64::from(size);
        let d8 = d2 + (d3 - d2) * f64::from(l) / f64::from(size);

        let d9 = site.rng.next_f64() * f64::from(size) / 16.0;
        let sin_step = f64::from(
            Sine::Beta.sin(f64::from(l as f32 * std::f32::consts::PI / size as f32)) + 1.0,
        );
        let d10 = sin_step * d9 + 1.0;
        let d11 = sin_step * d9 + 1.0;

        fill_blob(config, site, [d6, d7, d8], [d10, d11]);
    }
}

fn fill_blob<W: WorldGenVolume, R>(
    config: &OreConfig,
    site: &mut Site<'_, W, R>,
    [d6, d7, d8]: [f64; 3],
    [d10, d11]: [f64; 2],
) {
    let i1 = (d6 - d10 / 2.0).floor() as i32;
    let j1 = (d7 - d11 / 2.0).floor() as i32;
    let k1 = (d8 - d10 / 2.0).floor() as i32;
    let l1 = (d6 + d10 / 2.0).floor() as i32;
    let i2 = (d7 + d11 / 2.0).floor() as i32;
    let j2 = (d8 + d10 / 2.0).floor() as i32;
    let target = VoxelId(config.target.number());
    let state = VoxelId(config.state.number());

    for k2 in i1..=l1 {
        let d12 = (f64::from(k2) + 0.5 - d6) / (d10 / 2.0);
        if d12 * d12 >= 1.0 {
            continue;
        }
        for l2 in j1..=i2 {
            let d13 = (f64::from(l2) + 0.5 - d7) / (d11 / 2.0);
            if d12 * d12 + d13 * d13 >= 1.0 {
                continue;
            }
            for i3 in k1..=j2 {
                let d14 = (f64::from(i3) + 0.5 - d8) / (d10 / 2.0);
                if d12 * d12 + d13 * d13 + d14 * d14 < 1.0 {
                    let at = BlockPos::new(k2, l2, i3);
                    if site.get(at) == target {
                        site.set(at, state);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_random::legacy::LegacyRandom;
    use mcrs_minecraft_volume::BlockVolume;
    use mcrs_minecraft_worldgen_feature::placer::{BoxRegion, DeniedAccesses};

    fn place(config: &OreConfig, origin: BlockPos, world: &mut BoxRegion, rng: &mut LegacyRandom) {
        let states = world.world.clone();
        let mut denied = DeniedAccesses::default();
        place_beta_ore(
            config,
            &mut Site {
                volume: world,
                states: &states,
                denied: &mut denied,
                rng,
            },
            origin,
        );
    }

    fn anonymous_states() -> Vec<BlockStateId> {
        (0..3).filter_map(|n| BlockStateId::checked(n, 3)).collect()
    }

    fn stone() -> BlockStateId {
        anonymous_states()[1]
    }

    fn coal_ore() -> BlockStateId {
        anonymous_states()[2]
    }

    fn beta_coal_config() -> OreConfig {
        OreConfig {
            target: stone(),
            state: coal_ore(),
            size: 16,
        }
    }

    fn all_stone(width: i32, height: i32) -> BoxRegion {
        BoxRegion::new(
            BlockPos::new(0, 0, 0),
            BlockPos::new(width - 1, height - 1, width - 1),
            VoxelId(stone().number()),
        )
    }

    #[test]
    fn place_only_replaces_stone_target() {
        let config = beta_coal_config();

        let mut world = all_stone(32, 128);

        let non = BlockPos::new(12, 50, 12);
        world.seed(non, VoxelId(BlockStateId::AIR.number()));

        place(
            &config,
            BlockPos::new(0, 50, 0),
            &mut world,
            &mut LegacyRandom::new(12345),
        );

        assert!(
            world
                .blocks
                .iter()
                .all(|(_, state)| [stone(), coal_ore(), BlockStateId::AIR].contains(&state)),
            "ore placer must only write the target ore state"
        );
        assert!(world.blocks.iter().any(|(_, state)| state == coal_ore()));
        assert_eq!(
            world.block(non),
            Ok(BlockStateId::AIR),
            "non-stone cell must not be replaced"
        );
    }

    #[test]
    fn a_vein_sits_above_the_source_it_grew_from() {
        let config = beta_coal_config();
        let origin_y = 50;

        for seed in [12345u64, 381, 7, 99, 2024] {
            let mut world = all_stone(64, 128);
            place(
                &config,
                BlockPos::new(16, origin_y, 16),
                &mut world,
                &mut LegacyRandom::new(seed),
            );

            let lowest = world
                .blocks
                .iter()
                .filter(|(_, state)| *state == coal_ore())
                .map(|(at, _)| at.y)
                .min()
                .expect("the vein writes something");

            assert!(
                lowest > origin_y,
                "seed {seed}: the Beta +2 offset keeps every cell above {origin_y}, got {lowest}"
            );
        }
    }

    #[test]
    fn place_draw_count_anchor() {
        let config = OreConfig {
            target: stone(),
            state: coal_ore(),
            size: 8,
        };
        let mut world = all_stone(32, 128);

        let mut rng = LegacyRandom::new(12345);
        let state_before = rng.clone();

        place(&config, BlockPos::new(8, 40, 8), &mut world, &mut rng);

        let mut replay = state_before;
        replay.next_f32();
        replay.next_i32_bound(3);
        replay.next_i32_bound(3);
        for _ in 0..=config.size {
            replay.next_f64();
        }

        assert_eq!(
            rng, replay,
            "per-vein draw sequence must be exactly: 1 next_f32 + 2 next_i32_bound(3) + (size+1) next_f64"
        );
    }
}
