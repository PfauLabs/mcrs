use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos};

use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_minecraft_worldgen_feature_place::ore_beta::{OreConfig, place_beta_ore};

pub struct BetaOreBlockIds {
    pub stone: BlockStateId,
    pub sand: BlockStateId,
    pub clay: BlockStateId,
    pub dirt: BlockStateId,
    pub gravel: BlockStateId,
    pub coal: BlockStateId,
    pub iron: BlockStateId,
    pub gold: BlockStateId,
    pub redstone: BlockStateId,
    pub diamond: BlockStateId,
    pub lapis: BlockStateId,
    pub water: BlockStateId,
}

impl BetaOreBlockIds {
    pub fn resolve(blocks: &BlockDefinitions) -> Self {
        BetaOreBlockIds {
            stone: blocks.default_state_of(Block::Stone.id()),
            sand: blocks.default_state_of(Block::Sand.id()),
            clay: blocks.default_state_of(Block::Clay.id()),
            dirt: blocks.default_state_of(Block::Dirt.id()),
            gravel: blocks.default_state_of(Block::Gravel.id()),
            coal: blocks.default_state_of(Block::CoalOre.id()),
            iron: blocks.default_state_of(Block::IronOre.id()),
            gold: blocks.default_state_of(Block::GoldOre.id()),
            redstone: blocks.default_state_of(Block::RedstoneOre.id()),
            diamond: blocks.default_state_of(Block::DiamondOre.id()),
            lapis: blocks.default_state_of(Block::LapisOre.id()),
            water: blocks.default_state_of(Block::Water.id()),
        }
    }
}

fn place_ore<V: WorldGenVolume, R: Random>(
    config: &OreConfig,
    count: i32,
    y_bound: i32,
    chunk: ColumnPos,
    site: &mut Site<'_, V, R>,
) {
    for _ in 0..count {
        let x = chunk.x * 16 + site.rng.next_i32_bound(16);
        let y = site.rng.next_i32_bound(y_bound);
        let z = chunk.z * 16 + site.rng.next_i32_bound(16);
        place_beta_ore(config, site, BlockPos::new(x, y, z));
    }
}

fn place_clay<V: WorldGenVolume, R: Random>(
    count: i32,
    origin_x: i32,
    origin_z: i32,
    ids: &BetaOreBlockIds,
    site: &mut Site<'_, V, R>,
) {
    for _ in 0..count {
        let x = origin_x + site.rng.next_i32_bound(16);
        let y = site.rng.next_i32_bound(128);
        let z = origin_z + site.rng.next_i32_bound(16);
        place_clay_vein(BlockPos::new(x, y, z), ids, site);
    }
}

fn place_clay_vein<V: WorldGenVolume, R: Random>(
    origin: BlockPos,
    ids: &BetaOreBlockIds,
    site: &mut Site<'_, V, R>,
) {
    if site.get(origin) != VoxelId(ids.water.number()) {
        return;
    }
    place_beta_ore(
        &OreConfig {
            target: ids.sand,
            state: ids.clay,
            size: 32,
        },
        site,
        origin,
    );
}

pub fn apply_beta_ores_in<V: WorldGenVolume, R>(
    site: &mut Site<'_, V, R>,
    chunk_x: i32,
    chunk_z: i32,
    world_seed: i64,
    ids: &BetaOreBlockIds,
) {
    let mut rng =
        LegacyRandom::new(LegacyRandom::beta_chunk_seed(world_seed, chunk_x, chunk_z) as u64);
    place_all_ores(&mut site.with_rng(&mut rng), chunk_x, chunk_z, ids);
}

pub fn place_all_ores<V: WorldGenVolume, R: Random>(
    site: &mut Site<'_, V, R>,
    chunk_x: i32,
    chunk_z: i32,
    ids: &BetaOreBlockIds,
) {
    let stone = ids.stone;
    let origin_x = chunk_x * 16;
    let origin_z = chunk_z * 16;

    place_clay(10, origin_x, origin_z, ids, site);

    for (state, count, size, y_bound) in [
        (ids.dirt, 20, 32, 128),
        (ids.gravel, 10, 32, 128),
        (ids.coal, 20, 16, 128),
        (ids.iron, 20, 8, 64),
        (ids.gold, 2, 8, 32),
        (ids.redstone, 8, 7, 16),
        (ids.diamond, 1, 7, 16),
    ] {
        let config = OreConfig {
            target: stone,
            state,
            size,
        };
        place_ore(
            &config,
            count,
            y_bound,
            ColumnPos::new(chunk_x, chunk_z),
            site,
        );
    }

    let lapis_x = origin_x + site.rng.next_i32_bound(16);
    let lapis_y = site.rng.next_i32_bound(16) + site.rng.next_i32_bound(16);
    let lapis_z = origin_z + site.rng.next_i32_bound(16);
    let lapis_cfg = OreConfig {
        target: stone,
        state: ids.lapis,
        size: 6,
    };

    place_beta_ore(&lapis_cfg, site, BlockPos::new(lapis_x, lapis_y, lapis_z));
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_random::legacy::LegacyRandom;
    use mcrs_minecraft_registry_fixtures::corpus;
    use mcrs_minecraft_worldgen_feature::placer::{BoxRegion, DeniedAccesses};

    fn clay_vein(
        origin: BlockPos,
        ids: &BetaOreBlockIds,
        region: &mut BoxRegion,
        rng: &mut LegacyRandom,
    ) {
        let states = region.world.clone();
        let mut denied = DeniedAccesses::default();
        place_clay_vein(
            origin,
            ids,
            &mut Site {
                volume: region,
                states: &states,
                denied: &mut denied,
                rng,
            },
        );
    }

    fn filled(state: BlockStateId) -> BoxRegion {
        BoxRegion::new(
            BlockPos::new(-8, 40, -8),
            BlockPos::new(40, 100, 40),
            VoxelId(state.number()),
        )
    }

    #[test]
    fn clay_starts_only_in_water_and_turns_only_sand() {
        let ids = BetaOreBlockIds::resolve(corpus());
        let origin = BlockPos::new(8, 64, 8);
        let (sand, clay, water) = (ids.sand, ids.clay, ids.water);

        let mut shore = filled(ids.sand);
        shore.seed(origin, VoxelId(water.number()));
        clay_vein(origin, &ids, &mut shore, &mut LegacyRandom::new(7));
        assert!(
            shore.blocks.iter().any(|(_, state)| state == clay),
            "no clay placed"
        );
        assert!(
            shore
                .blocks
                .iter()
                .all(|(_, state)| state == sand || state == clay || state == water),
            "the vein wrote something other than clay"
        );

        let mut rock = filled(ids.stone);
        rock.seed(origin, VoxelId(water.number()));
        clay_vein(origin, &ids, &mut rock, &mut LegacyRandom::new(7));
        assert!(
            rock.blocks.iter().all(|(_, state)| state != clay),
            "clay replaced stone"
        );

        let mut dry = filled(ids.sand);
        let untouched = LegacyRandom::new(7);
        let mut rng = untouched.clone();
        clay_vein(origin, &ids, &mut dry, &mut rng);
        assert!(
            dry.blocks.iter().all(|(_, state)| state == sand),
            "clay started out of water"
        );
        assert_eq!(rng, untouched, "a vein that does not start draws nothing");
    }
}
