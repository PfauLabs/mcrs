use glam::IVec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
pub use mcrs_minecraft_worldgen_feature::proto::EndSpike;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_block_entity::{EndGatewayData, GeneratedBlockEntity};
use mcrs_minecraft_chunk::VoxelId;

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledEndPlatform {
    pub obsidian: VoxelId,
}

pub fn place_end_platform<W: WorldGenVolume>(
    config: &CompiledEndPlatform,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    for dz in -2..=2 {
        for dx in -2..=2 {
            for dy in -1..3 {
                let pos = at + IVec3::new(dx, dy, dz);
                let target = if dy == -1 {
                    config.obsidian
                } else {
                    site.states.air
                };
                if site.get(pos) != target {
                    site.set(pos, target);
                }
            }
        }
    }
    true
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledVoidStartPlatform {
    pub stone: VoxelId,
    pub cobblestone: VoxelId,
}

const VOID_PLATFORM_OFFSET: IVec3 = IVec3::new(8, 3, 8);
const VOID_PLATFORM_RADIUS: i32 = 16;

fn checkerboard_distance(xa: i32, za: i32, xb: i32, zb: i32) -> i32 {
    (xa - xb).abs().max((za - zb).abs())
}

pub fn place_void_start_platform<W: WorldGenVolume>(
    config: &CompiledVoidStartPlatform,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    let (chunk_x, chunk_z) = (at.x >> 4, at.z >> 4);
    if checkerboard_distance(chunk_x, chunk_z, 0, 0) > 1 {
        return true;
    }
    let y = at.y + VOID_PLATFORM_OFFSET.y;
    for z in chunk_z * 16..=chunk_z * 16 + 15 {
        for x in chunk_x * 16..=chunk_x * 16 + 15 {
            if checkerboard_distance(VOID_PLATFORM_OFFSET.x, VOID_PLATFORM_OFFSET.z, x, z)
                <= VOID_PLATFORM_RADIUS
            {
                let state = if x == VOID_PLATFORM_OFFSET.x && z == VOID_PLATFORM_OFFSET.z {
                    config.cobblestone
                } else {
                    config.stone
                };
                site.set(BlockPos::new(x, y, z), state);
            }
        }
    }
    true
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledEndPodium {
    pub active: bool,
    pub bedrock: VoxelId,
    pub end_stone: VoxelId,
    pub end_portal: VoxelId,
    pub wall_torch: [VoxelId; 4],
}

const PODIUM_RIM_RADIUS_SQR: f64 = 2.5 * 2.5;
const PODIUM_RADIUS_SQR: f64 = 3.5 * 3.5;

pub fn place_end_podium<W: WorldGenVolume>(
    config: &CompiledEndPodium,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    for z in at.z - 4..=at.z + 4 {
        for y in at.y - 1..=at.y + 32 {
            for x in at.x - 4..=at.x + 4 {
                let pos = BlockPos::new(x, y, z);
                let distance = f64::from((pos - at).length_squared());
                let inside_rim = distance < PODIUM_RIM_RADIUS_SQR;
                if !inside_rim && distance >= PODIUM_RADIUS_SQR {
                    continue;
                }
                if y < at.y {
                    if inside_rim {
                        site.set(pos, config.bedrock);
                    } else {
                        set_replacing(config.active, site, pos, config.end_stone);
                    }
                } else if y > at.y {
                    set_replacing(config.active, site, pos, site.states.air);
                } else if !inside_rim {
                    site.set(pos, config.bedrock);
                } else if config.active {
                    set_replacing(true, site, pos, config.end_portal);
                } else {
                    site.set(pos, site.states.air);
                }
            }
        }
    }

    for dy in 0..4 {
        site.set(at + IVec3::new(0, dy, 0), config.bedrock);
    }

    let center_of_pillar = at + IVec3::new(0, 2, 0);
    for (side, torch) in Direction::HORIZONTAL.iter().zip(config.wall_torch) {
        site.set(center_of_pillar + side.normal(), torch);
    }
    true
}

fn set_replacing<W: WorldGenVolume>(
    replacing: bool,
    site: &mut Site<'_, W>,
    pos: BlockPos,
    state: VoxelId,
) {
    if replacing && site.get(pos) == state {
        return;
    }
    site.set(pos, state);
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledEndGateway {
    pub exit: Option<[i32; 3]>,
    pub exact: bool,
    pub gateway: VoxelId,
    pub bedrock: VoxelId,
}

pub fn place_end_gateway<W: WorldGenVolume>(
    config: &CompiledEndGateway,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    for z in at.z - 1..=at.z + 1 {
        for y in at.y - 2..=at.y + 2 {
            for x in at.x - 1..=at.x + 1 {
                let same_x = x == at.x;
                let same_y = y == at.y;
                let same_z = z == at.z;
                let end = (y - at.y).abs() == 2;
                if same_x && same_y && same_z {
                    site.set(BlockPos::new(x, y, z), config.gateway);
                    if let Some(exit) = config.exit {
                        site.add_block_entity(GeneratedBlockEntity::EndGateway(EndGatewayData {
                            x,
                            y,
                            z,
                            age: 0,
                            exit_portal: Some(exit),
                            exact_teleport: config.exact,
                        }));
                    }
                } else if same_y {
                    site.set(BlockPos::new(x, y, z), site.states.air);
                } else if (end && same_x && same_z) || ((same_x || same_z) && !end) {
                    site.set(BlockPos::new(x, y, z), config.bedrock);
                } else {
                    site.set(BlockPos::new(x, y, z), site.states.air);
                }
            }
        }
    }
    true
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledEndIsland {
    pub end_stone: VoxelId,
}

pub fn place_end_island<W: WorldGenVolume>(
    config: &CompiledEndIsland,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    let mut size = site.rng.next_i32_bound(3) as f32 + 4.0;
    let mut y = 0;
    while size > 0.5 {
        let low = (-size).floor() as i32;
        let high = size.ceil() as i32;
        for x in low..=high {
            for z in low..=high {
                if (x * x + z * z) as f32 <= (size + 1.0) * (size + 1.0) {
                    site.set(at + IVec3::new(x, y, z), config.end_stone);
                }
            }
        }
        size -= site.rng.next_i32_bound(2) as f32 + 0.5;
        y -= 1;
    }
    true
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledEndSpikes {
    pub spikes: Vec<EndSpike>,
    pub obsidian: VoxelId,
    pub bedrock: VoxelId,
    pub fire: VoxelId,
    pub iron_bars: [VoxelId; 16],
}

const NUMBER_OF_SPIKES: i32 = 10;
const SPIKE_DISTANCE: f64 = 42.0;

pub fn seed_spikes(world_seed: i64) -> Vec<EndSpike> {
    let key = LegacyRandom::new(world_seed as u64).next_java_long() & 65535;
    let mut rng = LegacyRandom::new(key as u64);
    let mut sizes: Vec<i32> = (0..NUMBER_OF_SPIKES).collect();
    mcrs_minecraft_random::shuffle(&mut sizes, &mut rng);

    (0..NUMBER_OF_SPIKES)
        .zip(sizes)
        .map(|(index, size)| {
            let angle = 2.0
                * (-std::f64::consts::PI
                    + (std::f64::consts::PI / f64::from(NUMBER_OF_SPIKES)) * f64::from(index));
            EndSpike {
                center_x: (SPIKE_DISTANCE * angle.cos()).floor() as i32,
                center_z: (SPIKE_DISTANCE * angle.sin()).floor() as i32,
                radius: 2 + size / 3,
                height: 76 + size * 3,
                guarded: size == 1 || size == 2,
            }
        })
        .collect()
}

pub fn place_end_spike<W: WorldGenVolume>(
    config: &CompiledEndSpikes,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    for spike in &config.spikes {
        if spike.center_x >> 4 == at.x >> 4 && spike.center_z >> 4 == at.z >> 4 {
            place_spike(config, spike, site);
        }
    }
    true
}

fn place_spike<W: WorldGenVolume>(
    config: &CompiledEndSpikes,
    spike: &EndSpike,
    site: &mut Site<'_, W>,
) {
    let radius = spike.radius;
    let min_y = site.volume.extent().min_y.min(spike.height + 10);
    let max_y = site.volume.extent().min_y.max(spike.height + 10);
    for z in spike.center_z - radius..=spike.center_z + radius {
        for y in min_y..=max_y {
            for x in spike.center_x - radius..=spike.center_x + radius {
                let dx = f64::from(x - spike.center_x);
                let dz = f64::from(z - spike.center_z);
                if dx * dx + dz * dz <= f64::from(radius * radius + 1) && y < spike.height {
                    site.set(BlockPos::new(x, y, z), config.obsidian);
                } else if y > 65 {
                    site.set(BlockPos::new(x, y, z), site.states.air);
                }
            }
        }
    }

    if spike.guarded {
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                for dy in 0..=3 {
                    let top = dy == 3;
                    if dx.abs() != 2 && dz.abs() != 2 && !top {
                        continue;
                    }
                    let x_edge = dx == -2 || dx == 2 || top;
                    let z_edge = dz == -2 || dz == 2 || top;
                    let bars = iron_bars_index(
                        x_edge && dz != -2,
                        x_edge && dz != 2,
                        z_edge && dx != -2,
                        z_edge && dx != 2,
                    );
                    if let Some(&bars) = config.iron_bars.get(bars) {
                        site.set(
                            BlockPos::new(
                                spike.center_x + dx,
                                spike.height + dy,
                                spike.center_z + dz,
                            ),
                            bars,
                        );
                    }
                }
            }
        }
    }

    let _yaw = site.rng.next_f32() * 360.0;
    site.set(
        BlockPos::new(spike.center_x, spike.height, spike.center_z),
        config.bedrock,
    );
    site.set(
        BlockPos::new(spike.center_x, spike.height + 1, spike.center_z),
        config.fire,
    );
}

pub(crate) fn iron_bars_index(north: bool, south: bool, west: bool, east: bool) -> usize {
    usize::from(north) << 3 | usize::from(south) << 2 | usize::from(west) << 1 | usize::from(east)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_worldgen_feature::placer::DeniedAccesses;
    use mcrs_minecraft_worldgen_fixtures::{AIR, FakeVolume};

    const OBSIDIAN: VoxelId = VoxelId(1);
    const BEDROCK: VoxelId = VoxelId(2);
    const END_STONE: VoxelId = VoxelId(3);
    const END_PORTAL: VoxelId = VoxelId(4);
    const GATEWAY: VoxelId = VoxelId(5);
    const STONE: VoxelId = VoxelId(6);
    const COBBLESTONE: VoxelId = VoxelId(7);
    const FIRE: VoxelId = VoxelId(8);
    const TORCH: [VoxelId; 4] = [VoxelId(10), VoxelId(11), VoxelId(12), VoxelId(13)];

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

    fn quiet<T>(volume: &mut FakeVolume, run: impl FnOnce(&mut Site<'_, FakeVolume>) -> T) -> T {
        with_site(volume, &mut WorldgenRandom::new(0), run)
    }

    fn bars() -> [VoxelId; 16] {
        std::array::from_fn(|i| VoxelId(100 + i as u16))
    }

    #[test]
    fn an_end_platform_floors_five_by_five_and_skips_what_already_matches() {
        let config = CompiledEndPlatform { obsidian: OBSIDIAN };
        let mut volume = FakeVolume::default();
        volume.blocks.insert((1, -1, 1), OBSIDIAN);
        volume.blocks.insert((0, 1, 0), STONE);
        assert!(quiet(&mut volume, |site| place_end_platform(
            &config,
            site,
            BlockPos::new(0, 0, 0)
        )));

        assert_eq!(volume.voxel_in_area(BlockPos::new(2, -1, -2)), OBSIDIAN);
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(0, 1, 0)),
            AIR,
            "the stone over the floor is cleared"
        );
        assert_eq!(
            volume.writes.len(),
            25,
            "twenty-four floor cells plus the one air cell that differed"
        );
        assert!(
            volume
                .writes
                .windows(2)
                .all(|pair| (pair[0].0.2, pair[0].0.0, pair[0].0.1)
                    < (pair[1].0.2, pair[1].0.0, pair[1].0.1)),
            "z outermost, then x, then y: {:?}",
            volume.writes
        );
        assert!(
            volume
                .writes
                .iter()
                .all(|((x, y, z), _)| (-2..=2).contains(x)
                    && (-2..=2).contains(z)
                    && (-1..3).contains(y))
        );
    }

    #[test]
    fn the_fixed_stamps_stay_inside_one_column_of_their_origin() {
        let mut volume = FakeVolume::default();
        let at = BlockPos::new(100, 49, 0);
        quiet(&mut volume, |site| {
            place_end_platform(&CompiledEndPlatform { obsidian: OBSIDIAN }, site, at)
        });
        quiet(&mut volume, |site| {
            place_end_podium(&podium(false), site, at)
        });
        for ((x, _, z), _) in &volume.writes {
            assert!((x - at.x).abs() <= 15 && (z - at.z).abs() <= 15, "{x} {z}");
        }
    }

    fn podium(active: bool) -> CompiledEndPodium {
        CompiledEndPodium {
            active,
            bedrock: BEDROCK,
            end_stone: END_STONE,
            end_portal: END_PORTAL,
            wall_torch: TORCH,
        }
    }

    #[test]
    fn an_end_podium_builds_its_pillar_rim_and_torches() {
        let mut volume = FakeVolume::default();
        assert!(quiet(&mut volume, |site| place_end_podium(
            &podium(false),
            site,
            BlockPos::new(0, 0, 0)
        )));

        for y in 0..4 {
            assert_eq!(
                volume.voxel_in_area(BlockPos::new(0, y, 0)),
                BEDROCK,
                "pillar at {y}"
            );
        }
        for (face, side) in Direction::HORIZONTAL.iter().enumerate() {
            let pos = BlockPos::new(0, 2, 0) + side.normal();
            assert_eq!(volume.voxel_in_area(pos), TORCH[face]);
        }
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(3, 0, 0)),
            BEDROCK,
            "the rim ring"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(1, 0, 0)),
            AIR,
            "inactive: air inside the rim"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(1, -1, 0)),
            BEDROCK,
            "the bedrock floor under it"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(3, -1, 0)),
            END_STONE,
            "end stone under the rim"
        );

        let mut active = FakeVolume::default();
        quiet(&mut active, |site| {
            place_end_podium(&podium(true), site, BlockPos::new(0, 0, 0))
        });
        assert_eq!(active.voxel_in_area(BlockPos::new(1, 0, 0)), END_PORTAL);
    }

    #[test]
    fn an_active_podium_skips_cells_that_already_match() {
        let mut volume = FakeVolume::default();
        volume.blocks.insert((1, 3, 0), AIR);
        quiet(&mut volume, |site| {
            place_end_podium(&podium(true), site, BlockPos::new(0, 0, 0))
        });
        let rewrote = volume.writes.iter().any(|(pos, _)| *pos == (1, 3, 0));
        assert!(!rewrote, "an air cell above an active podium stays put");

        let mut inactive = FakeVolume::default();
        quiet(&mut inactive, |site| {
            place_end_podium(&podium(false), site, BlockPos::new(0, 0, 0))
        });
        assert!(inactive.writes.iter().any(|(pos, _)| *pos == (1, 3, 0)));
    }

    fn gateway(exit: Option<[i32; 3]>, exact: bool) -> CompiledEndGateway {
        CompiledEndGateway {
            exit,
            exact,
            gateway: GATEWAY,
            bedrock: BEDROCK,
        }
    }

    #[test]
    fn an_end_gateway_stamps_its_frame_and_records_its_exit() {
        let mut volume = FakeVolume::default();
        assert!(quiet(&mut volume, |site| place_end_gateway(
            &gateway(Some([100, 50, 0]), true),
            site,
            BlockPos::new(0, 0, 0)
        )));

        assert_eq!(volume.voxel_in_area(BlockPos::new(0, 0, 0)), GATEWAY);
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(1, 0, 0)),
            AIR,
            "the origin's own layer is air"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(0, 2, 0)),
            BEDROCK,
            "the cap"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(0, -2, 0)),
            BEDROCK,
            "the base"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(1, 1, 0)),
            BEDROCK,
            "an arm one off the axis"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(1, 2, 1)),
            AIR,
            "a corner of the cap"
        );
        assert_eq!(volume.writes.len(), 3 * 5 * 3);
        assert_eq!(
            volume.block_entities,
            vec![GeneratedBlockEntity::EndGateway(EndGatewayData {
                x: 0,
                y: 0,
                z: 0,
                age: 0,
                exit_portal: Some([100, 50, 0]),
                exact_teleport: true,
            })]
        );
    }

    #[test]
    fn an_end_island_shrinks_a_layer_per_draw() {
        let config = CompiledEndIsland {
            end_stone: END_STONE,
        };
        let mut volume = FakeVolume::default();
        let mut rng = WorldgenRandom::new(4242);
        assert!(with_site(&mut volume, &mut rng, |site| place_end_island(
            &config,
            site,
            BlockPos::new(0, 60, 0)
        )));

        let mut replay = WorldgenRandom::new(4242);
        let mut size = replay.next_i32_bound(3) as f32 + 4.0;
        let mut layers = 0;
        while size > 0.5 {
            layers += 1;
            size -= replay.next_i32_bound(2) as f32 + 0.5;
        }
        assert_eq!(rng, replay, "one draw for the radius, one per layer");
        assert!(layers >= 2);

        let written: std::collections::BTreeSet<i32> =
            volume.writes.iter().map(|((_, y, _), _)| *y).collect();
        assert_eq!(
            written,
            (60 - layers + 1..=60).collect(),
            "one layer per iteration, descending"
        );
        assert_eq!(volume.voxel_in_area(BlockPos::new(0, 60, 0)), END_STONE);
        assert!(
            volume
                .writes
                .iter()
                .all(|((x, _, z), _)| x.abs() <= 7 && z.abs() <= 7)
        );
    }

    #[test]
    fn the_seeded_spikes_lie_on_the_radius_forty_two_ring() {
        let spikes = seed_spikes(0);
        assert_eq!(spikes.len(), 10);
        let ring: Vec<(i32, i32)> = spikes.iter().map(|s| (s.center_x, s.center_z)).collect();
        assert_eq!(
            ring,
            vec![
                (42, 0),
                (33, 24),
                (12, 39),
                (-13, 39),
                (-34, 24),
                (-42, -1),
                (-34, -25),
                (-13, -40),
                (12, -40),
                (33, -25),
            ]
        );

        let mut sizes: Vec<i32> = spikes.iter().map(|s| (s.height - 76) / 3).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, (0..10).collect::<Vec<_>>(), "a permutation of 0..10");
        for spike in &spikes {
            let size = (spike.height - 76) / 3;
            assert_eq!(spike.radius, 2 + size / 3);
            assert_eq!(spike.guarded, size == 1 || size == 2);
        }
        assert_ne!(seed_spikes(1), spikes, "and it moves with the seed");
    }

    fn spikes_config(spikes: Vec<EndSpike>) -> CompiledEndSpikes {
        CompiledEndSpikes {
            spikes,
            obsidian: OBSIDIAN,
            bedrock: BEDROCK,
            fire: FIRE,
            iron_bars: bars(),
        }
    }

    #[test]
    fn a_guarded_spike_raises_its_column_and_draws_one_float() {
        let spike = EndSpike {
            center_x: 4,
            center_z: 4,
            radius: 2,
            height: 80,
            guarded: true,
        };
        let config = spikes_config(vec![spike]);
        let mut volume = FakeVolume::default();
        let mut rng = WorldgenRandom::new(4242);
        assert!(with_site(&mut volume, &mut rng, |site| place_end_spike(
            &config,
            site,
            BlockPos::new(0, 0, 0)
        )));

        let mut replay = WorldgenRandom::new(4242);
        replay.next_f32();
        assert_eq!(rng, replay, "one float, for the crystal's yaw");

        assert_eq!(
            volume.voxel_in_area(BlockPos::new(4, 0, 4)),
            OBSIDIAN,
            "down to the dimension floor"
        );
        assert_eq!(volume.voxel_in_area(BlockPos::new(4, 79, 4)), OBSIDIAN);
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(4, 80, 4)),
            BEDROCK,
            "under the crystal"
        );
        assert_eq!(volume.voxel_in_area(BlockPos::new(4, 81, 4)), FIRE);
        assert!(
            volume.writes.contains(&((6, 70, 6), AIR)),
            "inside the box but outside the radius, above 65"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(6, 80, 6)),
            config.iron_bars[iron_bars_index(true, false, true, false)],
            "a cage corner"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(4, 83, 4)),
            config.iron_bars[15],
            "the cage top"
        );
    }

    #[test]
    fn a_spike_outside_the_origins_chunk_is_skipped_entirely() {
        let config = spikes_config(vec![EndSpike {
            center_x: 40,
            center_z: 4,
            radius: 2,
            height: 80,
            guarded: false,
        }]);
        let mut volume = FakeVolume::default();
        let mut rng = WorldgenRandom::new(4242);
        let before = rng.clone();
        assert!(with_site(&mut volume, &mut rng, |site| place_end_spike(
            &config,
            site,
            BlockPos::new(0, 0, 0)
        )));
        assert!(volume.writes.is_empty());
        assert_eq!(rng, before);

        let mut volume = FakeVolume::default();
        let mut rng = WorldgenRandom::new(4242);
        with_site(&mut volume, &mut rng, |site| {
            place_end_spike(&config, site, BlockPos::new(32, 0, 0))
        });
        assert_ne!(rng, before, "the spike in this chunk draws its yaw");
        assert!(
            !volume
                .writes
                .iter()
                .any(|(_, state)| config.iron_bars.contains(state)),
            "an unguarded spike has no cage"
        );
    }

    #[test]
    fn the_void_start_platform_covers_its_nine_chunks() {
        let config = CompiledVoidStartPlatform {
            stone: STONE,
            cobblestone: COBBLESTONE,
        };
        let mut volume = FakeVolume::default();
        assert!(quiet(&mut volume, |site| place_void_start_platform(
            &config,
            site,
            BlockPos::new(0, 60, 0)
        )));
        assert_eq!(volume.writes.len(), 16 * 16);
        assert_eq!(volume.voxel_in_area(BlockPos::new(8, 63, 8)), COBBLESTONE);
        assert_eq!(volume.voxel_in_area(BlockPos::new(0, 63, 0)), STONE);

        let mut edge = FakeVolume::default();
        quiet(&mut edge, |site| {
            place_void_start_platform(&config, site, BlockPos::new(16, 60, 16))
        });
        assert_eq!(
            edge.writes.len(),
            9 * 9,
            "the checkerboard radius clips the far corner chunk"
        );

        let mut far = FakeVolume::default();
        quiet(&mut far, |site| {
            place_void_start_platform(&config, site, BlockPos::new(32, 60, 0))
        });
        assert!(far.writes.is_empty());
    }
}
