use glam::IVec3;
use mcrs_minecraft_core::{Mirror, Rotation};
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_random::{Random, block_pos_seed};
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, Site, WorldGenVolume, WorldStates};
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
) -> Result<&FrozenTemplate, PlaceError> {
    frozen
        .templates
        .get(id.0 as usize)
        .map(AsRef::as_ref)
        .ok_or(PlaceError::UnknownTemplate(id))
}

fn frozen_manifest(
    frozen: &FrozenStructures,
    id: TemplateId,
) -> Result<&TemplateManifest, PlaceError> {
    frozen.manifest(id).ok_or(PlaceError::UnknownTemplate(id))
}

pub fn column_clip(col: ColumnPos, y_sections: &[i32]) -> BoundingBox {
    let (first, last) = y_sections
        .first()
        .zip(y_sections.last())
        .map_or((0, 0), |(&first, &last)| (first, last));
    let min_y = first << SectionPos::BITS;
    let max_y = (last << SectionPos::BITS) + SectionPos::MASK as i32;
    BoundingBox {
        min: BlockPos::new(col.x * 16, min_y + 1, col.z * 16),
        max: BlockPos::new(col.x * 16 + 15, max_y, col.z * 16 + 15),
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one step's placement"
    )
)]
pub fn place_structures<W: WorldGenVolume>(
    frozen: &FrozenStructures,
    program: &FeatureProgram,
    run: &mut Run,
    volume: &mut W,
    states: &WorldStates,
    denied: &mut DeniedAccesses,
    starts: &[(ColumnPos, Start)],
    step: usize,
    clip: BoundingBox,
    decoration_seed: i64,
) -> Result<(), PlaceError> {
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
        let seed = decoration_seed
            .wrapping_add(i64::from(structure.step_index))
            .wrapping_add(10_000 * step as i64);
        let mut rng = WorldgenRandom::new(seed as u64);
        let mut site = Site {
            volume: &mut *volume,
            states,
            denied: &mut *denied,
            rng: &mut rng,
        };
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

fn sunk_bounds(piece: &DesertPyramidPiece, sink: i32) -> PieceBox {
    piece.bounds.moved(IVec3::new(
        0,
        piece.height_position - sink - piece.bounds.min.y,
        0,
    ))
}

#[expect(
    clippy::too_many_lines,
    reason = "pieces place in piece order, then the after-place hook runs"
)]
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
    for piece in &start.pieces {
        if !piece.bounds().block_box().intersects(clip) {
            continue;
        }
        match piece {
            Piece::Jigsaw(jigsaw) => {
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
            }
            Piece::DesertPyramid(piece) => {
                let Some(CompiledStructure::DesertPyramid(blocks)) =
                    program.structure(start.structure)
                else {
                    continue;
                };
                let sink = desert_pyramid_sink(blocks.world_seed, piece, structure);
                let mut canvas = PieceCanvas {
                    site: site.reborrow(),
                    spawns: &mut run.spawns,
                    bounds: sunk_bounds(piece, sink),
                    orientation: Some(piece.orientation),
                    clip,
                    keep: None,
                };
                paint_desert_pyramid(blocks, &mut canvas);
            }
            Piece::JungleTemple(piece) => {
                let Some(CompiledStructure::JungleTemple(blocks)) =
                    program.structure(start.structure)
                else {
                    continue;
                };
                let raised = piece.bounds.moved(IVec3::new(
                    0,
                    piece.height_position - piece.bounds.min.y,
                    0,
                ));
                let mut canvas = PieceCanvas {
                    site: site.reborrow(),
                    spawns: &mut run.spawns,
                    bounds: raised,
                    orientation: Some(piece.orientation),
                    clip,
                    keep: None,
                };
                paint_jungle_temple(blocks, &mut canvas);
            }
            Piece::SwampHut(piece) => {
                let Some(CompiledStructure::SwampHut(blocks)) = program.structure(start.structure)
                else {
                    continue;
                };
                let mut canvas = PieceCanvas {
                    site: site.reborrow(),
                    spawns: &mut run.spawns,
                    bounds: piece.bounds.moved(IVec3::new(
                        0,
                        piece.height_position - piece.bounds.min.y,
                        0,
                    )),
                    orientation: Some(piece.orientation),
                    clip,
                    keep: None,
                };
                paint_swamp_hut(blocks, &mut canvas, start.structure.0, &frozen.variants);
            }
            Piece::BuriedTreasure(piece) => {
                let Some(CompiledStructure::BuriedTreasure(blocks)) =
                    program.structure(start.structure)
                else {
                    continue;
                };
                let mut canvas = PieceCanvas {
                    site: site.reborrow(),
                    spawns: &mut run.spawns,
                    bounds: piece.bounds,
                    orientation: None,
                    clip,
                    keep: None,
                };
                paint_buried_treasure(blocks, &mut canvas);
            }
            Piece::Fortress(piece) => {
                let Some(CompiledStructure::Fortress(blocks)) = program.structure(start.structure)
                else {
                    continue;
                };
                let mut canvas = PieceCanvas {
                    site: site.reborrow(),
                    spawns: &mut run.spawns,
                    bounds: piece.bounds,
                    orientation: Some(piece.orientation),
                    clip,
                    keep: None,
                };
                paint_fortress(blocks, piece.kind, &mut canvas);
            }
            Piece::Shipwreck(piece) => {
                let Some(CompiledStructure::Shipwreck(chain)) = program.structure(start.structure)
                else {
                    continue;
                };
                let template = frozen_template(frozen, piece.template)?;
                let manifest = frozen_manifest(frozen, piece.template)?;
                paint_shipwreck(
                    chain,
                    template,
                    manifest,
                    piece,
                    &mut PieceTarget {
                        site: site.reborrow(),
                        spawns: &mut run.spawns,
                        clip,
                        reference,
                    },
                );
            }
            Piece::OceanRuin(piece) => {
                let (Some(CompiledStructure::OceanRuin(blocks)), StructureKind::OceanRuin(config)) =
                    (program.structure(start.structure), &structure.kind)
                else {
                    continue;
                };
                place_ocean_ruin(
                    blocks,
                    frozen,
                    config,
                    start.structure,
                    piece,
                    &mut PieceTarget {
                        site: site.reborrow(),
                        spawns: &mut run.spawns,
                        clip,
                        reference,
                    },
                );
            }
            Piece::RuinedPortal(piece) => {
                let Some(CompiledStructure::RuinedPortal(blocks)) =
                    program.structure(start.structure)
                else {
                    continue;
                };
                let template = frozen_template(frozen, piece.template)?;
                place_ruined_portal(
                    blocks,
                    piece,
                    template,
                    &mut PieceTarget {
                        site: site.reborrow(),
                        spawns: &mut run.spawns,
                        clip,
                        reference,
                    },
                );
            }
            Piece::OceanMonument(piece) => {
                let Some(CompiledStructure::OceanMonument(blocks)) =
                    program.structure(start.structure)
                else {
                    continue;
                };
                let mut canvas = PieceCanvas {
                    site: site.reborrow(),
                    spawns: &mut run.spawns,
                    bounds: piece.bounds,
                    orientation: Some(piece.orientation),
                    clip,
                    keep: None,
                };
                paint_ocean_monument(blocks, piece, &mut canvas);
            }
            Piece::Mineshaft(piece) => {
                let Some(CompiledStructure::Mineshaft(blocks)) = program.structure(start.structure)
                else {
                    continue;
                };
                paint_mineshaft(blocks, piece, site, &mut run.spawns, clip);
            }
            Piece::Igloo(piece) => {
                let Some(CompiledStructure::Igloo(blocks)) = program.structure(start.structure)
                else {
                    continue;
                };
                let Some(template) = piece.template.id(frozen) else {
                    continue;
                };
                let manifest = frozen_manifest(frozen, template)?;
                let template = frozen_template(frozen, template)?;
                paint_igloo(
                    blocks,
                    template,
                    manifest,
                    piece,
                    &mut PieceTarget {
                        site: site.reborrow(),
                        spawns: &mut run.spawns,
                        clip,
                        reference,
                    },
                );
            }
            Piece::NetherFossil(piece) => {
                let Some(CompiledStructure::NetherFossil(blocks)) =
                    program.structure(start.structure)
                else {
                    continue;
                };
                let template = frozen_template(frozen, piece.template)?;
                paint_nether_fossil(
                    blocks,
                    template,
                    piece,
                    &mut PieceTarget {
                        site: site.reborrow(),
                        spawns: &mut run.spawns,
                        clip,
                        reference,
                    },
                );
            }
            Piece::Stronghold(piece) => {
                let Some(CompiledStructure::Stronghold(blocks)) =
                    program.structure(start.structure)
                else {
                    continue;
                };
                let mut canvas = PieceCanvas {
                    site: site.reborrow(),
                    spawns: &mut run.spawns,
                    bounds: piece.bounds,
                    orientation: Some(piece.orientation),
                    clip,
                    keep: None,
                };
                paint_stronghold(blocks, piece.kind, piece.entry_door, &mut canvas);
            }
            Piece::EndCity(piece) => {
                let Some(CompiledStructure::EndCity(chains)) = program.structure(start.structure)
                else {
                    continue;
                };
                place_end_city_piece(
                    chains,
                    frozen,
                    piece,
                    &mut PieceTarget {
                        site: site.reborrow(),
                        spawns: &mut run.spawns,
                        clip,
                        reference,
                    },
                );
            }
            Piece::WoodlandMansion(piece) => {
                let Some(CompiledStructure::WoodlandMansion(blocks)) =
                    program.structure(start.structure)
                else {
                    continue;
                };
                let template = frozen_template(frozen, piece.template)?;
                let manifest = frozen_manifest(frozen, piece.template)?;
                place_woodland_mansion_piece(
                    blocks,
                    template,
                    manifest,
                    piece,
                    &mut PieceTarget {
                        site: site.reborrow(),
                        spawns: &mut run.spawns,
                        clip,
                        reference,
                    },
                );
            }
        }
    }
    match program.structure(start.structure) {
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

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one jigsaw element's placement"
    )
)]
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
