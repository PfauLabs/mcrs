use glam::IVec3;
use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_voxel::BlockPos;

#[derive(Clone, Debug)]
pub struct CompiledBamboo {
    pub probability: f32,
    pub supports_bamboo: StateMask,
    pub beneath_podzol_replaceable: StateMask,
    pub podzol: VoxelId,
    pub trunk: VoxelId,
    pub final_large: VoxelId,
    pub top_large: VoxelId,
    pub top_small: VoxelId,
}

pub fn place_bamboo<W: WorldGenVolume>(
    cfg: &CompiledBamboo,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    if !site.is_air(at) {
        return false;
    }
    if !site.holds(&cfg.supports_bamboo, at - IVec3::Y) {
        return true;
    }

    let height = site.rng.next_i32_bound(12) + 5;
    if site.rng.next_f32() < cfg.probability {
        let radius = site.rng.next_i32_bound(4) + 1;
        for x in at.x - radius..=at.x + radius {
            for z in at.z - radius..=at.z + radius {
                let dx = x - at.x;
                let dz = z - at.z;
                if dx * dx + dz * dz > radius * radius {
                    continue;
                }
                let y = site.height(HeightmapName::WorldSurface, x, z) - 1;
                if site.holds(&cfg.beneath_podzol_replaceable, BlockPos::new(x, y, z)) {
                    site.set(BlockPos::new(x, y, z), cfg.podzol);
                }
            }
        }
    }

    let mut y = at.y;
    for _ in 0..height {
        if !site.is_air(BlockPos::new(at.x, y, at.z)) {
            break;
        }
        site.set(BlockPos::new(at.x, y, at.z), cfg.trunk);
        y += 1;
    }

    if y - at.y >= 3 {
        site.set(BlockPos::new(at.x, y, at.z), cfg.final_large);
        site.set(BlockPos::new(at.x, y - 1, at.z), cfg.top_large);
        site.set(BlockPos::new(at.x, y - 2, at.z), cfg.top_small);
    }
    true
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;

    const DIRT: VoxelId = VoxelId(1);
    const PODZOL: VoxelId = VoxelId(2);
    const TRUNK: VoxelId = VoxelId(3);
    const FINAL_LARGE: VoxelId = VoxelId(4);
    const TOP_LARGE: VoxelId = VoxelId(5);
    const TOP_SMALL: VoxelId = VoxelId(6);
    const STONE: VoxelId = VoxelId(7);
    const ORIGIN: BlockPos = BlockPos::new(8, 64, 8);

    fn config(probability: f32) -> CompiledBamboo {
        CompiledBamboo {
            probability,
            supports_bamboo: mask_of([DIRT]),
            beneath_podzol_replaceable: mask_of([DIRT]),
            podzol: PODZOL,
            trunk: TRUNK,
            final_large: FINAL_LARGE,
            top_large: TOP_LARGE,
            top_small: TOP_SMALL,
        }
    }

    fn ground() -> BoxRegion {
        let mut volume = BoxRegion::arena();
        for x in ORIGIN.x - 8..=ORIGIN.x + 8 {
            for z in ORIGIN.z - 8..=ORIGIN.z + 8 {
                volume.seed(BlockPos::new(x, ORIGIN.y - 1, z), DIRT);
                volume.set_height(x, z, ORIGIN.y);
            }
        }
        volume
    }

    fn place(
        cfg: &CompiledBamboo,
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
        place_bamboo(cfg, &mut site, at)
    }

    #[test]
    fn a_stalk_grows_to_its_height_and_the_disc_costs_one_more_draw() {
        let cfg = config(1.0);
        let mut volume = ground();
        let mut rng = WorldgenRandom::new(0x2b00_b1e5);
        assert!(place(&cfg, &mut volume, &mut rng, ORIGIN));

        let mut replay = WorldgenRandom::new(0x2b00_b1e5);
        let height = replay.next_i32_bound(12) + 5;
        assert!(replay.next_f32() < 1.0);
        replay.next_i32_bound(4);
        assert_eq!(
            rng, replay,
            "height, podzol roll, disc radius — and no more"
        );

        let top = ORIGIN.y + height;
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(ORIGIN.x, top, ORIGIN.z)),
            FINAL_LARGE
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(ORIGIN.x, top - 1, ORIGIN.z)),
            TOP_LARGE
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(ORIGIN.x, top - 2, ORIGIN.z)),
            TOP_SMALL
        );
        assert_eq!(volume.voxel_in_area(ORIGIN), TRUNK);
        assert_eq!(
            volume.voxel_in_area(ORIGIN - IVec3::Y),
            PODZOL,
            "the disc replaces the ground it stands on"
        );
    }

    #[test]
    fn without_podzol_the_radius_is_never_drawn() {
        let cfg = config(0.0);
        let mut volume = ground();
        let mut rng = WorldgenRandom::new(99);
        assert!(place(&cfg, &mut volume, &mut rng, ORIGIN));

        let mut replay = WorldgenRandom::new(99);
        replay.next_i32_bound(12);
        replay.next_f32();
        assert_eq!(rng, replay, "height and the roll, no radius");
        assert!(
            volume.writes.iter().all(|(_, state)| *state != PODZOL),
            "no podzol at probability zero"
        );
    }

    #[test]
    fn wrong_ground_and_a_blocked_origin_draw_nothing() {
        for (stone_at, succeeds) in [(ORIGIN.y - 1, true), (ORIGIN.y, false)] {
            let cfg = config(1.0);
            let mut volume = ground();
            volume.seed(BlockPos::new(ORIGIN.x, stone_at, ORIGIN.z), STONE);
            let mut rng = WorldgenRandom::new(7);
            let before = rng.clone();
            assert_eq!(place(&cfg, &mut volume, &mut rng, ORIGIN), succeeds);
            assert_eq!(rng, before);
            assert!(volume.writes.is_empty());
        }
    }

    #[test]
    fn a_shaft_under_three_blocks_gets_no_tip() {
        let cfg = config(0.0);
        let mut volume = ground();
        volume.seed(BlockPos::new(ORIGIN.x, ORIGIN.y + 2, ORIGIN.z), STONE);
        let mut rng = WorldgenRandom::new(5150);
        assert!(place(&cfg, &mut volume, &mut rng, ORIGIN));
        assert!(
            volume
                .writes
                .iter()
                .all(|(_, state)| *state == TRUNK || *state == PODZOL),
            "only shaft blocks: {:?}",
            volume.writes
        );
    }
}
