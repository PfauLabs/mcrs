use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::BoundingBox;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random::{Random, shuffle};
use mcrs_minecraft_worldgen_feature::placer::WorldGenVolume;
use mcrs_minecraft_worldgen_structure::PieceBox;
use mcrs_minecraft_worldgen_structure::orient::Orientation;
use mcrs_voxel::BlockPos;

use crate::scattered::{DesertPyramidBlocks, collapsed_roof_pos, potential_suspicious_sand};
use crate::woodland_mansion::WoodlandMansionBlocks;

const fn block_pos_as_long(pos: BlockPos) -> i64 {
    const HORIZONTAL_MASK: i64 = (1 << 26) - 1;
    const Y_MASK: i64 = (1 << 12) - 1;
    let pos = pos.as_ivec3();
    ((pos.x as i64 & HORIZONTAL_MASK) << 38)
        | ((pos.z as i64 & HORIZONTAL_MASK) << 12)
        | (pos.y as i64 & Y_MASK)
}

pub fn desert_pyramid<W: WorldGenVolume>(
    b: &DesertPyramidBlocks,
    volume: &mut W,
    clip: BoundingBox,
    bounds: PieceBox,
    orientation: Orientation,
) {
    let suspicious = |volume: &mut W, pos: BlockPos| {
        if !clip.is_inside(pos) {
            return;
        }
        volume.set(pos, b.suspicious_sand);
        volume.add_block_entity(GeneratedBlockEntity::BrushableBlock {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            loot_table: Some(
                mcrs_minecraft_loot::loot_table_keys::ARCHAEOLOGY_DESERT_PYRAMID.to_string(),
            ),
            loot_table_seed: block_pos_as_long(pos),
            item: None,
            components: None,
        });
    };

    suspicious(
        volume,
        collapsed_roof_pos(b.world_seed, bounds, orientation),
    );

    let mut placements: Vec<BlockPos> = potential_suspicious_sand(bounds, orientation).collect();
    placements.sort_by_key(|pos| (pos.y, pos.z, pos.x));
    placements.dedup();
    let mut rng = LegacyRandom::new(b.world_seed as u64).fork_at(*bounds.block_box().center());
    shuffle(&mut placements, &mut rng);
    let mut to_place = placements.len().min(rng.next_i32_bound(3) as usize + 5);
    let sand = b.sand.get(orientation);
    for pos in placements {
        if to_place > 0 {
            to_place -= 1;
            suspicious(volume, pos);
        } else if clip.is_inside(pos) {
            volume.set(pos, sand);
        }
    }
}

pub fn woodland_mansion<W: WorldGenVolume>(
    b: &WoodlandMansionBlocks,
    volume: &mut W,
    clip: BoundingBox,
    piece_bounds: &[PieceBox],
) {
    let Some(bounds) = piece_bounds
        .iter()
        .map(|piece| piece.block_box())
        .reduce(BoundingBox::union)
    else {
        return;
    };
    let min_y = volume.extent().min_y;
    let floor = bounds.min.y;
    let world = volume.world();
    let (air, water, lava) = (
        world.air_states.clone(),
        world.water_states.clone(),
        world.lava_states.clone(),
    );
    let empty = |state: VoxelId| air.contains(state.0 as usize);
    let liquid =
        |state: VoxelId| water.contains(state.0 as usize) || lava.contains(state.0 as usize);
    for x in clip.min.x..=clip.max.x {
        for z in clip.min.z..=clip.max.z {
            let pos = BlockPos::new(x, floor, z);
            if empty(volume.get(pos))
                || !bounds.is_inside(pos)
                || !piece_bounds
                    .iter()
                    .any(|piece| piece.block_box().is_inside(pos))
            {
                continue;
            }
            for y in (min_y + 1..floor).rev() {
                let pos = BlockPos::new(x, y, z);
                let state = volume.get(pos);
                if !empty(state) && !liquid(state) {
                    break;
                }
                volume.set(pos, b.cobblestone);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_long_packs_like_the_reference() {
        assert_eq!(block_pos_as_long(BlockPos::new(0, 0, 0)), 0);
        assert_eq!(
            block_pos_as_long(BlockPos::new(1, 2, 3)),
            (1 << 38) | (3 << 12) | 2
        );
        assert_eq!(block_pos_as_long(BlockPos::new(-1, -1, -1)), -1);
        assert_eq!(
            block_pos_as_long(BlockPos::new(-16, 62, 25)),
            -4398046408642
        );
    }
}
