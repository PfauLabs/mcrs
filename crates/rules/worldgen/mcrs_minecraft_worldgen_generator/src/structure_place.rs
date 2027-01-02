use glam::IVec3;
use mcrs_minecraft_core::{Mirror, Rotation};
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_random::{Random, block_pos_seed};
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_feature::placer::{
    ColumnDecoration, DeniedAccesses, Site, WorldGenVolume,
};
use mcrs_minecraft_worldgen_template_place::{
    EntitySpawning, PieceTarget, Placement, SettingsRandom, place_template,
};
use mcrs_voxel::{BlockPos, BoundingBox, ColumnPos, SectionPos};

use crate::feature_program::{CompiledElement, CompiledStructure, FeatureProgram};
use crate::generator::{Run, decoration_seed};
use mcrs_minecraft_worldgen_feature::template::{FrozenTemplate, TemplateManifest};
use mcrs_minecraft_worldgen_structure::PieceBox;
use mcrs_minecraft_worldgen_structure::frozen::{
    ElementId, FrozenStructure, FrozenStructures, StructureId, StructureKind, TemplateId,
};
use mcrs_minecraft_worldgen_structure::piece::{DesertPyramidPiece, Piece, Start};
use mcrs_minecraft_worldgen_structure_place::buried_treasure::paint_buried_treasure;
use mcrs_minecraft_worldgen_structure_place::canvas::PieceCanvas;
use mcrs_minecraft_worldgen_structure_place::end_city::place_end_city_piece;
use mcrs_minecraft_worldgen_structure_place::fortress::paint_fortress;
use mcrs_minecraft_worldgen_structure_place::jungle_temple::paint_jungle_temple;
use mcrs_minecraft_worldgen_structure_place::mineshaft::paint_mineshaft;
use mcrs_minecraft_worldgen_structure_place::nether_fossil::paint_nether_fossil;
use mcrs_minecraft_worldgen_structure_place::ocean_monument::paint_ocean_monument;
use mcrs_minecraft_worldgen_structure_place::portal::place_ruined_portal;
use mcrs_minecraft_worldgen_structure_place::scattered::{paint_desert_pyramid, paint_swamp_hut};
use mcrs_minecraft_worldgen_structure_place::stronghold::paint_stronghold;
use mcrs_minecraft_worldgen_structure_place::template::place_ocean_ruin;
use mcrs_minecraft_worldgen_structure_place::template_piece::{paint_igloo, paint_shipwreck};
use mcrs_minecraft_worldgen_structure_place::woodland_mansion::place_woodland_mansion_piece;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PlaceError {
    #[error("a start names the structure {}, which is not frozen", .0.0)]
    UnknownStructure(StructureId),
    #[error("a piece names the template {}, which is not frozen", .0.0)]
    UnknownTemplate(TemplateId),
}

fn frozen_structure(
    frozen: &FrozenStructures,
    id: StructureId,
) -> Result<&FrozenStructure, PlaceError> {
    frozen.structure(id).ok_or(PlaceError::UnknownStructure(id))
}

fn frozen_template(
    frozen: &FrozenStructures,
    id: TemplateId,
) -> Result<(&FrozenTemplate, &TemplateManifest), PlaceError> {
    frozen
        .template(id)
        .map(|loaded| loaded.template.as_ref())
        .zip(frozen.manifest(id))
        .ok_or(PlaceError::UnknownTemplate(id))
}

pub fn column_clip(col: ColumnPos, layout: ColumnLayout) -> BoundingBox {
    let (first, last) = (layout.min_section_y(), layout.max_section_y());
    let min_y = first << SectionPos::BITS;
    let max_y = (last << SectionPos::BITS) + SectionPos::MASK as i32;
    BoundingBox {
        min: BlockPos::new(col.x * 16, min_y + 1, col.z * 16),
        max: BlockPos::new(col.x * 16 + 15, max_y, col.z * 16 + 15),
    }
}

pub(crate) fn place_structures<W: WorldGenVolume>(
    frozen: &FrozenStructures,
    program: &FeatureProgram,
    run: &mut Run,
    column: &mut ColumnDecoration<'_, W>,
    denied: &mut DeniedAccesses,
    starts: &[(ColumnPos, Start)],
    step: usize,
) -> Result<(), PlaceError> {
    let clip = column.clip;
    for group in starts.chunk_by(same_structure) {
        let Some((_, first)) = group.first() else {
            continue;
        };
        let structure = frozen_structure(frozen, first.structure)?;
        if structure.step as usize != step {
            continue;
        }
        let liquid = match &structure.kind {
            StructureKind::Jigsaw { config, .. } => config.liquid_settings,
            _ => LiquidSettings::default(),
        };
        let mut rng = column.feature_rng(step, structure.step_index as usize);
        let mut site = column.site(denied, &mut rng);
        for (_, start) in group {
            place_start(frozen, program, run, &mut site, start, clip, liquid)?;
        }
    }
    Ok(())
}

fn same_structure((_, a): &(ColumnPos, Start), (_, b): &(ColumnPos, Start)) -> bool {
    a.structure == b.structure
}

fn desert_pyramid_sink(
    world_seed: i64,
    piece: &DesertPyramidPiece,
    structure: &FrozenStructure,
) -> i32 {
    let PieceBox { min, max } = piece.bounds;
    let host = (min.x >> 4..=max.x >> 4)
        .flat_map(|x| (min.z >> 4..=max.z >> 4).map(move |z| ColumnPos::new(x, z)))
        .fold(ColumnPos::new(min.x >> 4, min.z >> 4), |best, column| {
            std::cmp::min_by(best, column, |a, b| a.decoration_order(*b))
        });
    let seed = decoration_seed(world_seed, host.x * 16, host.z * 16)
        .wrapping_add(i64::from(structure.step_index))
        .wrapping_add(10_000 * structure.step as i64);
    WorldgenRandom::new(seed as u64).next_i32_bound(3)
}

fn raised_bounds(bounds: PieceBox, height_position: i32) -> PieceBox {
    bounds.moved(IVec3::new(0, height_position - bounds.min.y, 0))
}

fn sunk_bounds(piece: &DesertPyramidPiece, sink: i32) -> PieceBox {
    piece.bounds.moved(IVec3::new(
        0,
        piece.height_position - sink - piece.bounds.min.y,
        0,
    ))
}

pub fn place_start<W: WorldGenVolume>(
    frozen: &FrozenStructures,
    program: &FeatureProgram,
    run: &mut Run,
    site: &mut Site<'_, W>,
    start: &Start,
    clip: BoundingBox,
    liquid: LiquidSettings,
) -> Result<(), PlaceError> {
    let structure = frozen_structure(frozen, start.structure)?;
    let Some(first) = start.pieces.first().map(Piece::bounds) else {
        return Ok(());
    };
    let centre = first.block_box().center();
    let reference = IVec3::new(centre.x, first.min.y, centre.z);
    let compiled = program.structure(start.structure);
    for piece in &start.pieces {
        if !piece.bounds().block_box().intersects(clip) {
            continue;
        }
        if let Piece::Jigsaw(jigsaw) = piece {
            place_element(
                program,
                run,
                site,
                jigsaw.element,
                jigsaw.position,
                reference,
                jigsaw.rotation,
                Some(clip),
                liquid,
            );
        } else if let Some(compiled) = compiled {
            let mut target = PieceTarget {
                site: site.reborrow(),
                spawns: &mut run.spawns,
                clip,
                reference,
            };
            paint_piece(
                frozen,
                structure,
                compiled,
                start.structure,
                piece,
                &mut target,
            )?;
        }
    }
    match compiled {
        Some(CompiledStructure::DesertPyramid(blocks)) => {
            for piece in &start.pieces {
                let Piece::DesertPyramid(piece) = piece else {
                    continue;
                };
                let sink = desert_pyramid_sink(blocks.world_seed, piece, structure);
                blocks.after_place(site, clip, sunk_bounds(piece, sink), piece.orientation);
            }
        }
        Some(CompiledStructure::WoodlandMansion(blocks)) => {
            let piece_bounds: Vec<PieceBox> = start.pieces.iter().map(Piece::bounds).collect();
            blocks.after_place(site, clip, &piece_bounds);
        }
        _ => {}
    }
    Ok(())
}

fn paint_piece<W: WorldGenVolume>(
    frozen: &FrozenStructures,
    structure: &FrozenStructure,
    compiled: &CompiledStructure,
    id: StructureId,
    piece: &Piece,
    target: &mut PieceTarget<'_, W>,
) -> Result<(), PlaceError> {
    match (compiled, piece) {
        (CompiledStructure::DesertPyramid(blocks), Piece::DesertPyramid(piece)) => {
            let sink = desert_pyramid_sink(blocks.world_seed, piece, structure);
            let bounds = sunk_bounds(piece, sink);
            paint_desert_pyramid(
                blocks,
                &mut PieceCanvas::over(target, bounds, Some(piece.orientation)),
            );
        }
        (CompiledStructure::JungleTemple(blocks), Piece::JungleTemple(piece)) => {
            let bounds = raised_bounds(piece.bounds, piece.height_position);
            paint_jungle_temple(
                blocks,
                &mut PieceCanvas::over(target, bounds, Some(piece.orientation)),
            );
        }
        (CompiledStructure::SwampHut(blocks), Piece::SwampHut(piece)) => {
            let bounds = raised_bounds(piece.bounds, piece.height_position);
            let mut canvas = PieceCanvas::over(target, bounds, Some(piece.orientation));
            paint_swamp_hut(blocks, &mut canvas, id.0, frozen.variants());
        }
        (CompiledStructure::BuriedTreasure(blocks), Piece::BuriedTreasure(piece)) => {
            paint_buried_treasure(blocks, &mut PieceCanvas::over(target, piece.bounds, None));
        }
        (CompiledStructure::Fortress(blocks), Piece::Fortress(piece)) => {
            let mut canvas = PieceCanvas::over(target, piece.bounds, Some(piece.orientation));
            paint_fortress(blocks, piece.kind, &mut canvas);
        }
        (CompiledStructure::OceanMonument(blocks), Piece::OceanMonument(piece)) => {
            let mut canvas = PieceCanvas::over(target, piece.bounds, Some(piece.orientation));
            paint_ocean_monument(blocks, piece, &mut canvas);
        }
        (CompiledStructure::Stronghold(blocks), Piece::Stronghold(piece)) => {
            let mut canvas = PieceCanvas::over(target, piece.bounds, Some(piece.orientation));
            paint_stronghold(blocks, piece.kind, piece.entry_door, &mut canvas);
        }
        (CompiledStructure::Mineshaft(blocks), Piece::Mineshaft(piece)) => {
            paint_mineshaft(blocks, piece, &mut target.site, target.spawns, target.clip);
        }
        (CompiledStructure::OceanRuin(blocks), Piece::OceanRuin(piece)) => {
            if let StructureKind::OceanRuin(config) = &structure.kind {
                place_ocean_ruin(blocks, frozen, config, id, piece, target);
            }
        }
        (CompiledStructure::EndCity(chains), Piece::EndCity(piece)) => {
            place_end_city_piece(chains, frozen, piece, target);
        }
        (CompiledStructure::Shipwreck(chain), Piece::Shipwreck(piece)) => {
            let (template, manifest) = frozen_template(frozen, piece.template)?;
            paint_shipwreck(chain, template, manifest, piece, target);
        }
        (CompiledStructure::RuinedPortal(blocks), Piece::RuinedPortal(piece)) => {
            let (template, manifest) = frozen_template(frozen, piece.template)?;
            place_ruined_portal(blocks, piece, template, manifest, target);
        }
        (CompiledStructure::Igloo(blocks), Piece::Igloo(piece)) => {
            if let Some(template) = piece.template.id(frozen) {
                let (template, manifest) = frozen_template(frozen, template)?;
                paint_igloo(blocks, template, manifest, piece, target);
            }
        }
        (CompiledStructure::NetherFossil(blocks), Piece::NetherFossil(piece)) => {
            let (template, manifest) = frozen_template(frozen, piece.template)?;
            paint_nether_fossil(blocks, template, manifest, piece, target);
        }
        (CompiledStructure::WoodlandMansion(blocks), Piece::WoodlandMansion(piece)) => {
            let (template, manifest) = frozen_template(frozen, piece.template)?;
            place_woodland_mansion_piece(blocks, template, manifest, piece, target);
        }
        _ => {}
    }
    Ok(())
}

pub fn place_element<W: WorldGenVolume>(
    program: &FeatureProgram,
    run: &mut Run,
    site: &mut Site<'_, W>,
    element: ElementId,
    position: IVec3,
    reference: IVec3,
    rotation: Rotation,
    clip: Option<BoundingBox>,
    liquid: LiquidSettings,
) -> bool {
    let Some(element) = program.element(element) else {
        return false;
    };
    match element {
        CompiledElement::Single {
            template,
            manifest,
            chain,
            liquid: over,
        } => {
            let Some(chain) = chain else {
                return false;
            };
            if template.palettes.is_empty() {
                return false;
            }
            let palette = LegacyRandom::new(block_pos_seed(position))
                .next_i32_bound(template.palettes.len() as i32) as usize;
            let jigsaws = manifest.jigsaws.get(palette).map_or(&[][..], Vec::as_slice);
            place_template(
                &Placement {
                    template,
                    jigsaws,
                    palette,
                    position,
                    reference,
                    rotation,
                    mirror: Mirror::None,
                    pivot: IVec3::ZERO,
                    random: SettingsRandom::Positional,
                    clip,
                    chain,
                    liquid: over.unwrap_or(liquid),
                    entities: EntitySpawning::Skip,
                },
                site,
                &mut run.spawns,
            )
        }
        CompiledElement::List(elements) => elements.iter().all(|inner| {
            place_element(
                program, run, site, *inner, position, reference, rotation, clip, liquid,
            )
        }),
        CompiledElement::Feature(nested) => nested.place(run, site, position.into(), &|_| true),
        CompiledElement::Empty => true,
    }
}
