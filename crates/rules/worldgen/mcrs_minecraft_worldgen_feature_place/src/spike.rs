use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_worldgen_feature::placer::{Predicate, Site, WorldGenVolume};
use mcrs_voxel::BlockPos;

#[derive(Clone, Debug)]
pub struct CompiledSpike {
    pub state: VoxelId,
    pub can_place_on: Predicate,
    pub can_replace: Predicate,
}

const ROOT_FLOOR: i32 = 50;

pub fn place_spike<W: WorldGenVolume>(
    cfg: &CompiledSpike,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    let floor = site.volume.extent().min_y + 2;
    let mut origin = at;
    while site.is_air(origin) && origin.y > floor {
        origin.y -= 1;
    }
    if !cfg.can_place_on.test(site, origin) {
        return false;
    }

    origin.y += site.rng.next_i32_bound(4);
    let height = site.rng.next_i32_bound(4) + 7;
    let width = height / 4 + site.rng.next_i32_bound(2);
    if width > 1 && site.rng.next_i32_bound(60) == 0 {
        origin.y += 10 + site.rng.next_i32_bound(30);
    }

    for y_off in 0..height {
        let scale = (1.0 - y_off as f32 / height as f32) * width as f32;
        let edge = scale.ceil() as i32;
        for xo in -edge..=edge {
            let dx = xo.abs() as f32 - 0.25;
            for zo in -edge..=edge {
                let dz = zo.abs() as f32 - 0.25;
                let inside = (xo == 0 && zo == 0) || dx * dx + dz * dz <= scale * scale;
                let kept = inside
                    && ((xo != -edge && xo != edge && zo != -edge && zo != edge)
                        || site.rng.next_f32() <= 0.75);
                if !kept {
                    continue;
                }
                replace(cfg, site, origin + IVec3::new(xo, y_off, zo));
                if y_off != 0 && edge > 1 {
                    replace(
                        cfg,
                        site,
                        BlockPos::new(origin.x + xo, origin.y - y_off, origin.z + zo),
                    );
                }
            }
        }
    }

    let root_width = (width - 1).clamp(0, 1);
    for xo in -root_width..=root_width {
        for zo in -root_width..=root_width {
            let mut cursor = BlockPos::new(origin.x + xo, origin.y - 1, origin.z + zo);
            let mut run = if xo.abs() == 1 && zo.abs() == 1 {
                site.rng.next_i32_bound(5)
            } else {
                50
            };
            while cursor.y > ROOT_FLOOR {
                let state = site.get(cursor);
                if !site.states.air_states.contains(state.0 as usize)
                    && !cfg.can_replace.test(site, cursor)
                    && state != cfg.state
                {
                    break;
                }
                site.set(cursor, cfg.state);
                cursor.y -= 1;
                run -= 1;
                if run <= 0 {
                    cursor.y -= site.rng.next_i32_bound(5) + 1;
                    run = site.rng.next_i32_bound(5);
                }
            }
        }
    }
    true
}

fn replace<W: WorldGenVolume>(cfg: &CompiledSpike, site: &mut Site<'_, W>, pos: BlockPos) {
    if site.is_air(pos) || cfg.can_replace.test(site, pos) {
        site.set(pos, cfg.state);
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_worldgen_fixtures::FakeVolume;

    const SNOW: VoxelId = VoxelId(1);
    const PACKED_ICE: VoxelId = VoxelId(2);
    const BEDROCK: VoxelId = VoxelId(3);
    const ORIGIN: BlockPos = BlockPos::new(8, 80, 8);

    fn with_site<T>(
        volume: &mut FakeVolume,
        rng: &mut WorldgenRandom,
        run: impl FnOnce(&mut Site<'_, FakeVolume>) -> T,
    ) -> T {
        let states = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        run(&mut Site {
            volume,
            states: &states,
            denied: &mut denied,
            rng,
        })
    }

    fn config() -> CompiledSpike {
        CompiledSpike {
            state: PACKED_ICE,
            can_place_on: Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: mask_of([SNOW]),
            },
            can_replace: Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: mask_of([SNOW]),
            },
        }
    }

    fn snowfield() -> FakeVolume {
        let mut volume = FakeVolume::default();
        for x in ORIGIN.x - 20..=ORIGIN.x + 20 {
            for z in ORIGIN.z - 20..=ORIGIN.z + 20 {
                volume.blocks.insert((x, 70, z), SNOW);
                for y in 40..70 {
                    volume.blocks.insert((x, y, z), BEDROCK);
                }
            }
        }
        volume
    }

    fn grounded_seed() -> u64 {
        for seed in 0..10_000u64 {
            let mut rng = WorldgenRandom::new(seed);
            if rng.next_i32_bound(4) != 0 {
                continue;
            }
            let height = rng.next_i32_bound(4) + 7;
            let width = height / 4 + rng.next_i32_bound(2);
            if width <= 1 || rng.next_i32_bound(60) == 0 {
                continue;
            }
            return seed;
        }
        panic!("no seed lands a spike flat on the snow");
    }

    #[test]
    fn a_spike_draws_its_shape_then_its_rim_then_its_roots() {
        let cfg = config();
        let seed = grounded_seed();
        let mut volume = snowfield();
        let mut rng = WorldgenRandom::new(seed);
        assert!(with_site(&mut volume, &mut rng, |site| place_spike(
            &cfg, site, ORIGIN
        )));

        let mut replay = WorldgenRandom::new(seed);
        assert_eq!(replay.next_i32_bound(4), 0);
        let height = replay.next_i32_bound(4) + 7;
        let width = height / 4 + replay.next_i32_bound(2);
        replay.next_i32_bound(60);

        let mut rim = 0;
        for y_off in 0..height {
            let scale = (1.0 - y_off as f32 / height as f32) * width as f32;
            let edge = scale.ceil() as i32;
            for xo in -edge..=edge {
                let dx = xo.abs() as f32 - 0.25;
                for zo in -edge..=edge {
                    let dz = zo.abs() as f32 - 0.25;
                    let inside = (xo == 0 && zo == 0) || dx * dx + dz * dz <= scale * scale;
                    if inside && (xo == -edge || xo == edge || zo == -edge || zo == edge) {
                        replay.next_f32();
                        rim += 1;
                    }
                }
            }
        }
        assert!(rim > 0, "the cone has a rim");

        let root_width = (width - 1).clamp(0, 1);
        for xo in -root_width..=root_width {
            for zo in -root_width..=root_width {
                if xo.abs() == 1 && zo.abs() == 1 {
                    replay.next_i32_bound(5);
                }
            }
        }
        assert_eq!(rng, replay, "shape, rim, then one draw per diagonal root");
        assert!(volume.writes.iter().all(|(_, state)| *state == PACKED_ICE));
    }

    #[test]
    fn ground_the_predicate_refuses_draws_nothing() {
        let cfg = config();
        let mut volume = FakeVolume::default();
        for x in ORIGIN.x - 4..=ORIGIN.x + 4 {
            for z in ORIGIN.z - 4..=ORIGIN.z + 4 {
                for y in 40..=70 {
                    volume.blocks.insert((x, y, z), BEDROCK);
                }
            }
        }
        let mut rng = WorldgenRandom::new(11);
        let before = rng.clone();
        assert!(!with_site(&mut volume, &mut rng, |site| place_spike(
            &cfg, site, ORIGIN
        )));
        assert_eq!(rng, before);
        assert!(volume.writes.is_empty());
    }

    mod exhaustive {
        use super::*;

        #[test]
        fn the_footprint_never_leaves_the_window() {
            let cfg = config();
            for seed in 0..48u64 {
                let mut volume = snowfield();
                let mut rng = WorldgenRandom::new(seed);
                with_site(&mut volume, &mut rng, |site| {
                    place_spike(&cfg, site, ORIGIN)
                });
                for ((x, _, z), _) in &volume.writes {
                    assert!(
                        (x - ORIGIN.x).abs() <= 16 && (z - ORIGIN.z).abs() <= 16,
                        "write at {x},{z} left the volume on seed {seed}"
                    );
                }
            }
        }
    }
}
