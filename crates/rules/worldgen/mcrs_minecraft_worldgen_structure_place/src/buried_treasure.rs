use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_worldgen_feature::compile::{BlockResolver, FeatureCompileError};
use mcrs_minecraft_worldgen_feature::placer::{StateMask, WorldGenVolume, WorldStates};
use mcrs_minecraft_worldgen_template_place::{block_mask, state};
use mcrs_voxel::BlockPos;

use crate::canvas::{ChestStates, PieceCanvas};
use mcrs_minecraft_block_key::block_keys::Block;

#[derive(Clone, Debug)]
pub struct BuriedTreasureBlocks {
    pub sand: VoxelId,
    pub resting: StateMask,
    pub open: StateMask,
    pub chest: ChestStates,
}

impl BuriedTreasureBlocks {
    pub fn compile(
        blocks: &impl BlockResolver,
        world: &WorldStates,
    ) -> Result<Self, FeatureCompileError> {
        let mut open = fixedbitset::FixedBitSet::clone(&world.air_states);
        open.union_with(&world.water_states);
        open.union_with(&world.lava_states);
        Ok(BuriedTreasureBlocks {
            sand: state(blocks, Block::Sand, &[])?,
            resting: block_mask(
                blocks,
                &[
                    Block::Sandstone,
                    Block::Stone,
                    Block::Andesite,
                    Block::Granite,
                    Block::Diorite,
                ],
            )?,
            open: open.into(),
            chest: ChestStates::compile(blocks)?,
        })
    }
}

pub fn paint_buried_treasure<W: WorldGenVolume, R: Random>(
    b: &BuriedTreasureBlocks,
    c: &mut PieceCanvas<'_, W, R>,
) {
    let (x, z) = (c.bounds.min.x, c.bounds.min.z);
    let floor = c.site.volume.extent().min_y;
    let mut pos = BlockPos::new(x, c.site.height(HeightmapName::OceanFloorWg, x, z), z);
    while pos.y > floor {
        let below = c.site.get(pos + IVec3::NEG_Y);
        if b.resting.contains(below.0 as usize) {
            let current = c.site.get(pos);
            let soft = if b.open.contains(current.0 as usize) {
                b.sand
            } else {
                current
            };
            for direction in Direction::ALL {
                let relative = pos + direction.normal();
                if !c.site.holds(&b.open, relative) {
                    continue;
                }
                let open_below = c.site.holds(&b.open, relative + IVec3::NEG_Y);
                let fill = if open_below && direction != Direction::Up {
                    below
                } else {
                    soft
                };
                c.site.set(relative, fill);
            }
            c.create_chest(
                &b.chest,
                pos.x,
                pos.y,
                pos.z,
                mcrs_minecraft_loot::loot_table_keys::CHESTS_BURIED_TREASURE,
            );
            return;
        }
        pos.y -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_random::legacy::LegacyRandom;
    use mcrs_minecraft_worldgen_feature::placer::{BoxRegion, DeniedAccesses, Site, mask_of};
    use mcrs_minecraft_worldgen_structure::PieceBox;
    use mcrs_voxel::BoundingBox;

    const AIR: VoxelId = VoxelId(0);
    const STONE: VoxelId = VoxelId(1);
    const WATER: VoxelId = VoxelId(2);
    const GRAVEL: VoxelId = VoxelId(3);
    const SAND: VoxelId = VoxelId(4);
    const CHEST: VoxelId = VoxelId(5);

    fn blocks() -> BuriedTreasureBlocks {
        BuriedTreasureBlocks {
            sand: SAND,
            resting: mask_of([STONE]),
            open: mask_of([AIR, WATER]),
            chest: ChestStates {
                facing: [CHEST; 4],
                states: mask_of([CHEST]),
            },
        }
    }

    fn region() -> BoxRegion {
        let mut region = BoxRegion::new(BlockPos::new(0, 0, 0), BlockPos::new(15, 31, 15), AIR)
            .floor(4, STONE)
            .with_height(|_, _, _, _| 12);
        for y in 5..=7 {
            region.seed_layer(y, GRAVEL);
        }
        for y in 8..=11 {
            region.seed_layer(y, WATER);
        }
        region.world.air_states = mask_of([AIR]);
        region.world.solid_render = mask_of([STONE, GRAVEL]);
        region
    }

    #[test]
    fn the_walk_rests_the_chest_on_the_first_stone_and_fills_the_open_neighbours() {
        let mut region = region();
        region.seed(BlockPos::new(9, 5, 9), WATER);
        region.seed(BlockPos::new(10, 5, 9), WATER);
        region.seed(BlockPos::new(10, 4, 9), AIR);
        let world = region.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = LegacyRandom::new(7);
        let mut spawns = Vec::new();
        let mut canvas = PieceCanvas {
            site: Site {
                volume: &mut region,
                states: &world,
                denied: &mut denied,
                rng: &mut rng,
            },
            spawns: &mut spawns,
            bounds: PieceBox::new(BoundingBox::from_corners(
                BlockPos::new(9, 90, 9),
                BlockPos::new(9, 90, 9),
            )),
            orientation: None,
            clip: BoundingBox {
                min: BlockPos::new(0, 1, 0),
                max: BlockPos::new(15, 31, 15),
            },
            keep: None,
        };
        paint_buried_treasure(&blocks(), &mut canvas);
        assert_eq!(
            region.writes,
            vec![
                (BlockPos::new(10, 5, 9), STONE),
                (BlockPos::new(9, 5, 9), CHEST),
            ]
        );
        assert_eq!(region.block_entities.len(), 1);
        assert_eq!(rng, {
            let mut replay = LegacyRandom::new(7);
            replay.next_java_long();
            replay
        });
    }

    #[test]
    fn a_column_with_no_resting_block_places_nothing_and_draws_nothing() {
        let mut region = region();
        for y in 0..=4 {
            region.seed_layer(y, GRAVEL);
        }
        let world = region.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = LegacyRandom::new(7);
        let mut spawns = Vec::new();
        let mut canvas = PieceCanvas {
            site: Site {
                volume: &mut region,
                states: &world,
                denied: &mut denied,
                rng: &mut rng,
            },
            spawns: &mut spawns,
            bounds: PieceBox::new(BoundingBox::from_corners(
                BlockPos::new(9, 90, 9),
                BlockPos::new(9, 90, 9),
            )),
            orientation: None,
            clip: BoundingBox {
                min: BlockPos::new(0, 1, 0),
                max: BlockPos::new(15, 31, 15),
            },
            keep: None,
        };
        paint_buried_treasure(&blocks(), &mut canvas);
        assert!(region.writes.is_empty());
        assert!(region.block_entities.is_empty());
        assert_eq!(rng, LegacyRandom::new(7));
    }
}
