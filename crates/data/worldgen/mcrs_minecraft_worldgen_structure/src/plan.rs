use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::legacy::LegacyRandom;

use crate::frozen::StructureKind;
use crate::hardcoded;
use crate::jigsaw;
use crate::piece::{BuriedTreasurePiece, Piece};
use crate::scattered;
use crate::site::{Context, Site, SiteWorld};

pub fn site(ctx: &mut Context<'_, impl SiteWorld>) -> Option<Site> {
    let mut rng = LegacyRandom::large_feature(ctx.seed, ctx.chunk.x, ctx.chunk.z);
    let structure = ctx.structure;
    let (position, stub) = match &structure.kind {
        StructureKind::Jigsaw { start_pool, config } => {
            jigsaw::jigsaw_site(ctx, *start_pool, config, &mut rng)?
        }
        StructureKind::BuriedTreasure => ctx.on_top_of_chunk_centre(HeightmapName::OceanFloorWg)?,
        StructureKind::DesertPyramid => scattered::DESERT_PYRAMID.site(ctx)?,
        StructureKind::EndCity => ctx.lowest_corner_site(&mut rng)?,
        StructureKind::Fortress => hardcoded::fortress::site(ctx, &mut rng)?,
        StructureKind::Igloo => hardcoded::igloo::site(ctx, &mut rng)?,
        StructureKind::JungleTemple => scattered::JUNGLE_TEMPLE.site(ctx)?,
        StructureKind::Mineshaft { mineshaft_type, .. } => {
            hardcoded::mineshaft::site(*mineshaft_type, ctx, &mut rng)?
        }
        StructureKind::NetherFossil { height, .. } => {
            hardcoded::nether_fossil::site(height, ctx, &mut rng)?
        }
        StructureKind::OceanMonument { surrounding } => {
            hardcoded::ocean_monument::site(surrounding, ctx, &mut rng)?
        }
        StructureKind::OceanRuin(config) => hardcoded::ocean_ruin::site(config, ctx, &mut rng)?,
        StructureKind::RuinedPortal {
            setups,
            portals,
            giant_portals,
        } => hardcoded::ruined_portal::site(setups, portals, giant_portals, ctx, &mut rng)?,
        StructureKind::Shipwreck { is_beached, .. } => {
            hardcoded::shipwreck::site(*is_beached, ctx, &mut rng)?
        }
        StructureKind::Stronghold => hardcoded::stronghold::site(ctx, &mut rng)?,
        StructureKind::SwampHut => scattered::SWAMP_HUT.site(ctx)?,
        StructureKind::WoodlandMansion => ctx.lowest_corner_site(&mut rng)?,
        StructureKind::Unplaced => return None,
    };
    let biome_ok = structure
        .biomes
        .contains(usize::from(ctx.world.biome_at(position)));
    Some(Site {
        position,
        biome_ok,
        rng,
        stub,
    })
}

pub fn layout(ctx: &mut Context<'_, impl SiteWorld>, site: Site) -> Vec<Piece> {
    let structure = ctx.structure;
    match &structure.kind {
        StructureKind::Jigsaw { config, .. } => jigsaw::layout(ctx, config, site)
            .into_iter()
            .map(Piece::Jigsaw)
            .collect(),
        StructureKind::BuriedTreasure => vec![Piece::BuriedTreasure(
            BuriedTreasurePiece::in_chunk(ctx.chunk),
        )],
        StructureKind::DesertPyramid => scattered::DESERT_PYRAMID.layout(ctx, site),
        StructureKind::EndCity => hardcoded::end_city::layout(ctx, site),
        StructureKind::Fortress => hardcoded::fortress::layout(ctx, site),
        StructureKind::Igloo => hardcoded::igloo::layout(ctx, site),
        StructureKind::JungleTemple => scattered::JUNGLE_TEMPLE.layout(ctx, site),
        StructureKind::Mineshaft { mineshaft_type, .. } => {
            hardcoded::mineshaft::layout(*mineshaft_type, ctx, site)
        }
        StructureKind::NetherFossil { templates, .. } => {
            hardcoded::nether_fossil::layout(templates, ctx, site)
        }
        StructureKind::OceanMonument { .. } => hardcoded::ocean_monument::layout(ctx, site),
        StructureKind::OceanRuin(config) => hardcoded::ocean_ruin::layout(config, ctx, site),
        StructureKind::RuinedPortal { setups, .. } => {
            hardcoded::ruined_portal::layout(setups, ctx, site)
        }
        StructureKind::Shipwreck {
            is_beached,
            templates,
        } => hardcoded::shipwreck::layout(*is_beached, templates, ctx, site),
        StructureKind::Stronghold => hardcoded::stronghold::layout(ctx, site),
        StructureKind::SwampHut => scattered::SWAMP_HUT.layout(ctx, site),
        StructureKind::WoodlandMansion => hardcoded::woodland_mansion::layout(ctx, site),
        StructureKind::Unplaced => Vec::new(),
    }
}
