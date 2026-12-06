use glam::IVec3;
use mcrs_minecraft_block_predicate::predicate::HeightmapName;
use mcrs_minecraft_core::Mirror;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_worldgen_feature::template::{bounding_box, transform};

use super::on_top_of_chunk_centre;
use crate::orient::random_rotation;
use crate::piece::{IglooPiece, IglooTemplate, Piece};
use crate::piece_box::PieceBox;
use crate::site::{Context, Site, SiteWorld, Stub};

pub const TEMPLATES: &[ResourceLocation<'static>] = &[
    IglooTemplate::Top.location(),
    IglooTemplate::Middle.location(),
    IglooTemplate::Bottom.location(),
];

const LAYOUT_HEIGHT: i32 = 90;

pub fn site(
    ctx: &mut Context<'_, impl SiteWorld>,
    _rng: &mut LegacyRandom,
) -> Option<(IVec3, Stub)> {
    on_top_of_chunk_centre(ctx, HeightmapName::WorldSurfaceWg)
}

pub fn layout(ctx: &mut Context<'_, impl SiteWorld>, mut site: Site) -> Vec<Piece> {
    let start = IVec3::new(
        ctx.chunk.min_block(0).x,
        LAYOUT_HEIGHT,
        ctx.chunk.min_block(0).z,
    );
    let rotation = random_rotation(&mut site.rng);
    let entrance = start
        + transform(
            IVec3::new(3, 0, 0),
            Mirror::None,
            rotation,
            IglooTemplate::Top.pivot(),
        );
    let lowered = ctx
        .world
        .free_height(entrance.x, entrance.z, HeightmapName::WorldSurfaceWg)
        - LAYOUT_HEIGHT
        - 1;
    let size = |template: IglooTemplate| {
        template
            .id(ctx.frozen)
            .and_then(|id| ctx.frozen.manifest(id))
            .map(|manifest| manifest.size)
    };
    let (Some(top), Some(middle), Some(bottom)) = (
        size(IglooTemplate::Top),
        size(IglooTemplate::Middle),
        size(IglooTemplate::Bottom),
    ) else {
        return Vec::new();
    };
    let piece = |template: IglooTemplate, depth: i32| {
        let position = start + template.offset() - IVec3::new(0, depth, 0);
        let size = match template {
            IglooTemplate::Top => top,
            IglooTemplate::Middle => middle,
            IglooTemplate::Bottom => bottom,
        };
        Piece::Igloo(IglooPiece {
            template,
            position,
            rotation,
            bounds: PieceBox::new(bounding_box(
                size,
                position,
                rotation,
                Mirror::None,
                template.pivot(),
            )),
            height: position.y + lowered,
        })
    };
    let mut pieces = Vec::new();
    if site.rng.next_f64() < 0.5 {
        let depth = site.rng.next_i32_bound(8) + 4;
        pieces.push(piece(IglooTemplate::Bottom, depth * 3));
        for i in 0..depth - 1 {
            pieces.push(piece(IglooTemplate::Middle, i * 3));
        }
    }
    pieces.push(piece(IglooTemplate::Top, 0));
    pieces
}
