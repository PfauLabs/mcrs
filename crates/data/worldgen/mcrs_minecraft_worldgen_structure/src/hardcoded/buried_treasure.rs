use crate::piece_box::PieceBox;
use glam::IVec3;
use mcrs_minecraft_block_predicate::predicate::HeightmapName;
use mcrs_minecraft_core::BoundingBox;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_voxel::BlockPos;

use super::on_top_of_chunk_centre;
use crate::piece::{BuriedTreasurePiece, Piece};
use crate::site::{Context, Site, SiteWorld, Stub};

pub fn site(
    ctx: &mut Context<'_, impl SiteWorld>,
    _rng: &mut LegacyRandom,
) -> Option<(IVec3, Stub)> {
    on_top_of_chunk_centre(ctx, HeightmapName::OceanFloorWg)
}

pub fn layout(ctx: &mut Context<'_, impl SiteWorld>, _site: Site) -> Vec<Piece> {
    let corner = ctx.chunk.min_block(BuriedTreasurePiece::LAYOUT_Y);
    let offset = BlockPos::new(
        corner.x + BuriedTreasurePiece::CHUNK_OFFSET,
        corner.y,
        corner.z + BuriedTreasurePiece::CHUNK_OFFSET,
    );
    vec![Piece::BuriedTreasure(BuriedTreasurePiece {
        bounds: PieceBox::new(BoundingBox::point(offset)),
    })]
}
