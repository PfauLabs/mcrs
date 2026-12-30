use glam::IVec3;
use mcrs_minecraft_core::{Direction, Mirror};
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_worldgen_feature::compile::{BlockResolver, FeatureCompileError};
use mcrs_minecraft_worldgen_feature::placer::WorldGenVolume;
use mcrs_minecraft_worldgen_structure::frozen::FrozenStructures;
use mcrs_minecraft_worldgen_structure::piece::EndCityPiece;
use mcrs_minecraft_worldgen_template_place::{
    CompiledChain, EntitySpawning, PieceTarget, PosedTemplate, elytra_frame, ignore_blocks,
    place_positional, shulker,
};
use mcrs_voxel::BlockPos;

use crate::template_piece::seed_container_loot;
use mcrs_minecraft_block_entity::is_loot_container;
use mcrs_minecraft_block_key::block_keys::Block;

#[derive(Clone, Debug)]
pub struct EndCityChains {
    overwrite: CompiledChain,
    keep_air: CompiledChain,
}

impl EndCityChains {
    pub fn compile(blocks: &impl BlockResolver) -> Result<Self, FeatureCompileError> {
        Ok(EndCityChains {
            overwrite: ignore_blocks(blocks, &[Block::StructureBlock])?,
            keep_air: ignore_blocks(blocks, &[Block::Air, Block::StructureBlock])?,
        })
    }
}

pub fn place_end_city_piece<W: WorldGenVolume>(
    chains: &EndCityChains,
    frozen: &FrozenStructures,
    piece: &EndCityPiece,
    target: &mut PieceTarget<'_, W>,
) {
    let (Some(template), Some(manifest)) = (
        frozen.templates.get(piece.template.0 as usize),
        frozen.manifest(piece.template),
    ) else {
        return;
    };
    let chain = if piece.overwrite {
        &chains.overwrite
    } else {
        &chains.keep_air
    };
    let posed = PosedTemplate {
        template,
        jigsaws: &manifest.jigsaws,
        position: piece.position,
        rotation: piece.rotation,
        mirror: Mirror::None,
        pivot: IVec3::ZERO,
    };
    let Some(palette) = place_positional(
        posed,
        chain,
        LiquidSettings::ApplyWaterlogging,
        EntitySpawning::Skip,
        target,
    ) else {
        return;
    };
    let PieceTarget {
        site, spawns, clip, ..
    } = target;
    let markers = manifest.markers.get(palette).map_or(&[][..], Vec::as_slice);
    for (pos, metadata) in posed.markers(markers, None) {
        if metadata.starts_with("Chest") {
            let chest = BlockPos::from(pos - IVec3::Y);
            if clip.is_inside(chest) {
                seed_container_loot(
                    site,
                    chest,
                    mcrs_minecraft_loot::loot_table_keys::CHESTS_END_CITY_TREASURE,
                    is_loot_container,
                );
            }
        } else if clip.is_inside(pos.into()) {
            if metadata.starts_with("Sentry") {
                spawns.push(shulker(pos.into(), site.rng));
            } else if metadata.starts_with("Elytra") {
                let facing = piece.rotation.rotate(Direction::South);
                spawns.push(elytra_frame(pos.into(), facing, site.rng));
            }
        }
    }
}
