use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_voxel::{BoundingBox, ColumnPos};
use std::collections::HashMap;

use super::super::fault::Checked;
use super::super::fault::Fault;
use super::super::fault::OrFault;
use bytes::Buf;
use glam::IVec3;
use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_core::Rotation;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_worldgen_feature::template::Projection;
use mcrs_minecraft_worldgen_fixtures::dump_string;

use super::structure_sites::build_index;
use super::structure_sites::dimension;
use mcrs_minecraft_structure_piece::piece::Junction;
use mcrs_minecraft_worldgen_generator_fixtures::structures::frozen_shared;
use mcrs_minecraft_worldgen_seed_map::StartBuffers;
use mcrs_minecraft_worldgen_structure::frozen::{
    ElementId, FrozenElement, FrozenStructures, TemplateId,
};
use mcrs_minecraft_worldgen_structure::piece::{Piece, Start};

const MAGIC: &[u8; 8] = b"MCJIGSW0";

struct DumpPiece {
    element: String,
    projection: Projection,
    position: IVec3,
    rotation: Rotation,
    bounds: BoundingBox,
    ground_level_delta: i32,
    junctions: Vec<Junction>,
}

struct DumpStart {
    bounds: BoundingBox,
    pieces: Vec<DumpPiece>,
}

struct DumpCase {
    chunk: ColumnPos,
    start: Option<DumpStart>,
}

struct DumpStructure {
    id: String,
    cases: Vec<DumpCase>,
}

struct DumpSeed {
    seed: i64,
    dimensions: Vec<(String, Vec<DumpStructure>)>,
}

fn read_projection(r: &mut impl Buf) -> Checked<Projection> {
    match r.get_u8() {
        0 => Ok(Projection::Rigid),
        1 => Ok(Projection::TerrainMatching),
        other => Err(Fault::new(format!("unknown projection {other}"))),
    }
}

fn read_box(r: &mut impl Buf) -> BoundingBox {
    let min = IVec3::new(r.get_i32_le(), r.get_i32_le(), r.get_i32_le());
    let max = IVec3::new(r.get_i32_le(), r.get_i32_le(), r.get_i32_le());
    BoundingBox {
        min: min.into(),
        max: max.into(),
    }
}

fn read_all<B: Buf, T>(r: &mut B, mut read: impl FnMut(&mut B) -> Checked<T>) -> Checked<Vec<T>> {
    let count = r.get_u32_le();
    let mut items = Vec::new();
    for _ in 0..count {
        items.push(read(r)?);
    }
    Ok(items)
}

fn read_junction(r: &mut impl Buf) -> Checked<Junction> {
    Ok(Junction {
        source_x: r.get_i32_le(),
        source_ground_y: r.get_i32_le(),
        source_z: r.get_i32_le(),
        delta_y: r.get_i32_le(),
        dest_projection: read_projection(r)?,
    })
}

fn read_piece(r: &mut impl Buf) -> Checked<DumpPiece> {
    let element = dump_string(r);
    let projection = read_projection(r)?;
    let position = IVec3::new(r.get_i32_le(), r.get_i32_le(), r.get_i32_le());
    let rotation = Rotation::ALL
        .get(r.get_u8() as usize)
        .copied()
        .or_fault("the dump names an unknown rotation")?;
    let bounds = read_box(r);
    let ground_level_delta = r.get_i32_le();
    let junctions = read_all(r, read_junction)?;
    Ok(DumpPiece {
        element,
        projection,
        position,
        rotation,
        bounds,
        ground_level_delta,
        junctions,
    })
}

fn read_case(r: &mut bytes::Bytes) -> Checked<DumpCase> {
    let chunk = ColumnPos::new(r.get_i32_le(), r.get_i32_le());
    let start = if r.get_u8() == 1 {
        let bounds = read_box(r);
        let pieces = read_all(r, read_piece)?;
        Some(DumpStart { bounds, pieces })
    } else {
        None
    };
    Ok(DumpCase { chunk, start })
}

fn read_structure(r: &mut bytes::Bytes) -> Checked<DumpStructure> {
    let id = dump_string(r);
    let _set = dump_string(r);
    let cases = read_all(r, read_case)?;
    Ok(DumpStructure { id, cases })
}

fn read_dimension(r: &mut bytes::Bytes) -> Checked<(String, Vec<DumpStructure>)> {
    let dimension = dump_string(r);
    let structures = read_all(r, read_structure)?;
    Ok((dimension, structures))
}

fn read_seed(r: &mut bytes::Bytes) -> Checked<DumpSeed> {
    let seed = r.get_i64_le();
    let dimensions = read_all(r, read_dimension)?;
    Ok(DumpSeed { seed, dimensions })
}

fn read_dump() -> Checked<Vec<DumpSeed>> {
    let source = fixture("structure_layouts");
    let mut r = bytes::Bytes::from(source.dump(MAGIC));
    let seeds = read_all(&mut r, read_seed)?;
    assert!(!r.has_remaining(), "trailing bytes in {}", source.name());
    Ok(seeds)
}

fn render(
    frozen: &FrozenStructures,
    template_names: &HashMap<TemplateId, &ResourceLocationBuf>,
    element: ElementId,
) -> Checked<String> {
    let element = frozen
        .elements()
        .get(element.0 as usize)
        .or_fault("a frozen element")?;
    match element {
        FrozenElement::Single {
            template, legacy, ..
        } => {
            let location = template_names.get(template).or_fault("a template name")?;
            Ok(format!(
                "{}:{location}",
                if *legacy { "legacy" } else { "single" }
            ))
        }
        FrozenElement::List { elements, .. } => {
            let mut inner = Vec::new();
            for element in elements {
                inner.push(render(frozen, template_names, *element)?);
            }
            Ok(format!("list[{}]", inner.join(",")))
        }
        FrozenElement::Feature {
            feature: Holder::Reference(id),
            ..
        } => Ok(format!("feature:{id}")),
        FrozenElement::Feature {
            feature: Holder::Inline(_),
            ..
        } => Err(Fault::new(
            "the oracle renders a feature by its registry key",
        )),
        FrozenElement::Empty => Ok("empty".to_string()),
    }
}

mod exhaustive {
    use super::*;

    fn check_piece(
        frozen: &FrozenStructures,
        template_names: &HashMap<TemplateId, &ResourceLocationBuf>,
        label: &str,
        piece_index: usize,
        piece: &Piece,
        want: &DumpPiece,
    ) -> Checked {
        let Piece::Jigsaw(piece) = piece else {
            return Err(Fault::new(format!(
                "{label} piece #{piece_index}: not a jigsaw piece"
            )));
        };
        let label = format!("{label} piece #{piece_index} {}", want.element);
        assert_eq!(
            render(frozen, template_names, piece.element)?,
            want.element,
            "{label}: element"
        );
        assert_eq!(piece.projection, want.projection, "{label}: projection");
        assert_eq!(piece.position, want.position, "{label}: position");
        assert_eq!(piece.rotation, want.rotation, "{label}: rotation");
        assert_eq!(piece.bounds.block_box(), want.bounds, "{label}: box");
        assert_eq!(
            piece.ground_level_delta, want.ground_level_delta,
            "{label}: ground_level_delta"
        );
        assert_eq!(piece.junctions, want.junctions, "{label}: junctions");
        Ok(())
    }

    fn check_start(
        frozen: &FrozenStructures,
        template_names: &HashMap<TemplateId, &ResourceLocationBuf>,
        label: &str,
        pair: Option<(&Start, &DumpStart)>,
    ) -> Checked<usize> {
        let Some((start, expected)) = pair else {
            return Ok(0);
        };
        assert_eq!(start.bounds, expected.bounds, "{label}: start box");
        assert_eq!(
            start.pieces.len(),
            expected.pieces.len(),
            "{label}: piece count"
        );
        for (i, (piece, want)) in start.pieces.iter().zip(&expected.pieces).enumerate() {
            check_piece(frozen, template_names, label, i, piece, want)?;
        }
        Ok(start.pieces.len())
    }

    #[test]
    fn structure_layouts_match_the_oracle() {
        let dump = read_dump().expect("the layouts dump");
        assert_eq!(dump.len(), 5, "the dump lost seeds");
        let frozen = frozen_shared();
        let template_names: HashMap<TemplateId, &ResourceLocationBuf> = (0..)
            .map(TemplateId)
            .zip(frozen.templates())
            .map(|(id, loaded)| (id, &loaded.name))
            .collect();
        let mut cases = 0;
        let mut present = 0;
        let mut pieces = 0;
        for entry in &dump {
            let seed = entry.seed;
            assert_eq!(entry.dimensions.len(), 2);
            for (dimension_id, structures) in &entry.dimensions {
                let index = build_index(&dimension(dimension_id).expect("a known dimension"), seed)
                    .expect("the structure index");
                let mut buffers = StartBuffers::default();
                let mut reader = index.reader(&mut buffers);
                for structure in structures {
                    let id = frozen
                        .structure_id(&ResourceLocationBuf::read(&structure.id).unwrap())
                        .unwrap();
                    assert_eq!(structure.cases.len(), 16, "{}: cases", structure.id);
                    for case in &structure.cases {
                        let ColumnPos { x, z } = case.chunk;
                        let label = format!("seed {seed} {} at chunk ({x}, {z})", structure.id);
                        cases += 1;
                        let ours = reader
                            .site(case.chunk, id)
                            .filter(|site| site.biome_ok)
                            .and_then(|site| reader.start(case.chunk, id, site));
                        assert_eq!(ours.is_some(), case.start.is_some(), "{label}: present");
                        let pair = ours.as_ref().zip(case.start.as_ref());
                        present += usize::from(pair.is_some());
                        pieces += check_start(frozen, &template_names, &label, pair).expect(&label);
                    }
                }
            }
        }
        assert_eq!((cases, present, pieces), (5 * 28 * 16, 206, 28011));
    }
}
