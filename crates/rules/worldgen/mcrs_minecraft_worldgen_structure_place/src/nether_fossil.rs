use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Mirror;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_worldgen_feature::compile::{BlockResolver, FeatureCompileError};
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_minecraft_worldgen_feature::template::{FrozenTemplate, TemplateManifest};
use mcrs_minecraft_worldgen_structure::PieceBox;
use mcrs_minecraft_worldgen_structure::orient::random_rotation;
use mcrs_minecraft_worldgen_structure::piece::NetherFossilPiece;
use mcrs_minecraft_worldgen_template_place::{
    CompiledChain, EntitySpawning, PieceTarget, PosedTemplate, ignore_blocks, place_positional,
    state,
};
use mcrs_voxel::{BlockPos, BoundingBox};

use mcrs_minecraft_block_key::block_keys::Block;

#[derive(Clone, Debug)]
pub struct NetherFossilBlocks {
    pub chain: CompiledChain,
    pub dried_ghast: VoxelId,
    pub world_seed: i64,
}

impl NetherFossilBlocks {
    pub fn compile(
        blocks: &impl BlockResolver,
        world_seed: i64,
    ) -> Result<Self, FeatureCompileError> {
        Ok(NetherFossilBlocks {
            chain: ignore_blocks(blocks, &[Block::Air, Block::StructureBlock])?,
            dried_ghast: state(blocks, Block::DriedGhast, &[])?,
            world_seed,
        })
    }
}

pub fn paint_nether_fossil<W: WorldGenVolume>(
    b: &NetherFossilBlocks,
    template: &FrozenTemplate,
    manifest: &TemplateManifest,
    piece: &NetherFossilPiece,
    target: &mut PieceTarget<'_, W>,
) {
    if template.palettes.is_empty() {
        return;
    }
    let mut widened = PieceTarget {
        site: target.site.reborrow(),
        spawns: &mut *target.spawns,
        clip: target.clip.union(piece.bounds.block_box()),
        reference: target.reference,
    };
    place_positional(
        PosedTemplate {
            template,
            jigsaws: &manifest.jigsaws,
            position: piece.position,
            rotation: piece.rotation,
            mirror: Mirror::None,
            pivot: IVec3::ZERO,
        },
        &b.chain,
        LiquidSettings::ApplyWaterlogging,
        EntitySpawning::Spawn,
        &mut widened,
    );
    place_dried_ghast(b, &mut widened.site, piece.bounds, widened.clip);
}

fn place_dried_ghast<W: WorldGenVolume>(
    b: &NetherFossilBlocks,
    site: &mut Site<'_, W>,
    fossil: PieceBox,
    clip: BoundingBox,
) {
    let mut rng = LegacyRandom::new(b.world_seed as u64).fork_at(*fossil.block_box().center());
    if rng.next_f32() >= 0.5 {
        return;
    }
    let x = fossil.min.x + rng.next_i32_bound(fossil.max.x - fossil.min.x + 1);
    let z = fossil.min.z + rng.next_i32_bound(fossil.max.z - fossil.min.z + 1);
    let pos = BlockPos::new(x, fossil.min.y, z);
    let air = site.is_air(pos);
    if air && clip.is_inside(pos) {
        let rotation = random_rotation(&mut rng);
        let state = site.states.rotate_state(b.dried_ghast, rotation);
        site.set(pos, state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};
    use mcrs_minecraft_worldgen_fixtures::BoxRegion;

    const AIR: VoxelId = VoxelId(0);
    const STONE: VoxelId = VoxelId(1);
    const GHAST: VoxelId = VoxelId(2);

    const FOSSIL: PieceBox = PieceBox {
        min: BlockPos::new(10, 12, 10),
        max: BlockPos::new(16, 16, 14),
    };

    fn blocks(world_seed: i64) -> NetherFossilBlocks {
        NetherFossilBlocks {
            chain: Vec::new(),
            dried_ghast: GHAST,
            world_seed,
        }
    }

    fn floored(floor_top: i32) -> BoxRegion {
        let mut region = BoxRegion::new(BlockPos::new(0, 0, 0), BlockPos::new(31, 31, 31), AIR)
            .floor(floor_top, STONE);
        region.world.air_states = mask_of([AIR]);
        region
    }

    fn ghast(b: &NetherFossilBlocks, region: &mut BoxRegion, fossil: PieceBox, clip: BoundingBox) {
        let world = region.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = WorldgenRandom::new(0);
        let mut site = Site {
            volume: region,
            states: &world,
            denied: &mut denied,
            rng: &mut rng,
        };
        place_dried_ghast(b, &mut site, fossil, clip);
    }

    fn coin_passes(world_seed: i64) -> bool {
        LegacyRandom::new(world_seed as u64)
            .fork_at(*FOSSIL.block_box().center())
            .next_f32()
            < 0.5
    }

    #[test]
    fn the_dried_ghast_lands_on_the_fossil_floor_when_its_cell_is_air() {
        let passing = (0..).find(|&seed| coin_passes(seed)).unwrap();
        let failing = (0..).find(|&seed| !coin_passes(seed)).unwrap();
        let everything = FOSSIL.block_box().inflated(16);

        let mut region = floored(11);
        ghast(&blocks(passing), &mut region, FOSSIL, everything);
        let [(pos, state)] = region.writes[..] else {
            panic!("one write, got {:?}", region.writes);
        };
        assert_eq!(state, GHAST);
        assert_eq!(pos.y, FOSSIL.min.y);
        assert!(FOSSIL.block_box().is_inside(pos));

        let mut region = floored(11);
        ghast(&blocks(failing), &mut region, FOSSIL, everything);
        assert!(region.writes.is_empty());

        let mut region = floored(12);
        ghast(&blocks(passing), &mut region, FOSSIL, everything);
        assert!(region.writes.is_empty());

        let mut region = floored(11);
        let elsewhere = BoundingBox::from_corners(BlockPos::new(0, 0, 0), BlockPos::new(0, 0, 0));
        ghast(&blocks(passing), &mut region, FOSSIL, elsewhere);
        assert!(region.writes.is_empty());
    }
}
