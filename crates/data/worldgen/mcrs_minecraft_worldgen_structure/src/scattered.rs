use glam::IVec3;
use mcrs_minecraft_block_predicate::predicate::HeightmapName;

use crate::orient::{Orientation, orient_box};
use crate::piece::{DesertPyramidPiece, JungleTemplePiece, Piece, SwampHutPiece};
use crate::piece_box::PieceBox;
use crate::site::{Context, Site, SiteWorld, Stub};

#[derive(Debug, Clone, Copy)]
pub(crate) enum SiteRule {
    FlatTerrain,
    ChunkCentre,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum HeightRule {
    LowestCorner,
    MeanCorner,
    MeanColumn,
}

impl HeightRule {
    fn height_position<W: SiteWorld>(self, ctx: &mut Context<'_, W>, bounds: PieceBox) -> i32 {
        let heightmap = HeightmapName::MotionBlockingNoLeaves;
        let corners = [
            (bounds.min.x, bounds.min.z),
            (bounds.min.x, bounds.max.z),
            (bounds.max.x, bounds.min.z),
            (bounds.max.x, bounds.max.z),
        ];
        match self {
            HeightRule::LowestCorner => corners
                .into_iter()
                .map(|(x, z)| ctx.world.free_height(x, z, heightmap))
                .min()
                .unwrap_or_default(),
            HeightRule::MeanCorner => {
                let total: i32 = corners
                    .into_iter()
                    .map(|(x, z)| ctx.world.free_height(x, z, heightmap))
                    .sum();
                total / 4
            }
            HeightRule::MeanColumn => {
                let (mut total, mut count) = (0, 0);
                for z in bounds.min.z..=bounds.max.z {
                    for x in bounds.min.x..=bounds.max.x {
                        total += ctx.world.free_height(x, z, heightmap);
                        count += 1;
                    }
                }
                total.checked_div(count).unwrap_or_default()
            }
        }
    }
}

pub(crate) struct Scattered {
    pub width: i32,
    pub height: i32,
    pub depth: i32,
    pub layout_floor: i32,
    pub site: SiteRule,
    pub height_rule: HeightRule,
    pub piece: fn(PieceBox, Orientation, i32) -> Piece,
}

pub(crate) const DESERT_PYRAMID: Scattered = Scattered {
    width: DesertPyramidPiece::WIDTH,
    height: DesertPyramidPiece::HEIGHT,
    depth: DesertPyramidPiece::DEPTH,
    layout_floor: DesertPyramidPiece::LAYOUT_FLOOR,
    site: SiteRule::FlatTerrain,
    height_rule: HeightRule::LowestCorner,
    piece: |bounds, orientation, height_position| {
        Piece::DesertPyramid(DesertPyramidPiece {
            bounds,
            orientation,
            height_position,
        })
    },
};

pub(crate) const JUNGLE_TEMPLE: Scattered = Scattered {
    width: JungleTemplePiece::WIDTH,
    height: JungleTemplePiece::HEIGHT,
    depth: JungleTemplePiece::DEPTH,
    layout_floor: JungleTemplePiece::LAYOUT_FLOOR,
    site: SiteRule::FlatTerrain,
    height_rule: HeightRule::MeanCorner,
    piece: |bounds, orientation, height_position| {
        Piece::JungleTemple(JungleTemplePiece {
            bounds,
            orientation,
            height_position,
        })
    },
};

pub(crate) const SWAMP_HUT: Scattered = Scattered {
    width: SwampHutPiece::WIDTH,
    height: SwampHutPiece::HEIGHT,
    depth: SwampHutPiece::DEPTH,
    layout_floor: SwampHutPiece::LAYOUT_FLOOR,
    site: SiteRule::ChunkCentre,
    height_rule: HeightRule::MeanColumn,
    piece: |bounds, orientation, height_position| {
        Piece::SwampHut(SwampHutPiece {
            bounds,
            orientation,
            height_position,
        })
    },
};

impl Scattered {
    pub(crate) fn site<W: SiteWorld>(&self, ctx: &mut Context<'_, W>) -> Option<(IVec3, Stub)> {
        match self.site {
            SiteRule::FlatTerrain => ctx.single_piece_site(self.width, self.depth),
            SiteRule::ChunkCentre => ctx.on_top_of_chunk_centre(HeightmapName::WorldSurfaceWg),
        }
    }

    pub(crate) fn layout<W: SiteWorld>(
        &self,
        ctx: &mut Context<'_, W>,
        mut site: Site,
    ) -> Vec<Piece> {
        let orientation = Orientation::random(&mut site.rng);
        let origin = ctx.chunk.min_block(self.layout_floor).as_ivec3();
        let bounds = orient_box(orientation, origin, self.width, self.height, self.depth);
        let height_position = self.height_rule.height_position(ctx, bounds);
        vec![(self.piece)(bounds, orientation, height_position)]
    }
}
