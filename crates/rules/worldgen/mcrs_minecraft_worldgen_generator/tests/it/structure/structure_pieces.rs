use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::HashMap;

use crate::fault::{Checked, Fault};

use bytes::Buf;
use glam::IVec3;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt::{Budget, EncodedTag};
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use mcrs_minecraft_worldgen_fixtures::dump_string;
use mcrs_minecraft_worldgen_structure::piece_nbt::PieceContext;
use mcrs_voxel::{BoundingBox, ColumnPos};

use super::structure_sites::build_index;
use super::structure_sites::dimension;
use super::template_parity::canonical;
use mcrs_minecraft_worldgen_generator_fixtures::structures::frozen_shared;
use mcrs_minecraft_worldgen_seed_map::StartBuffers;
use mcrs_minecraft_worldgen_seed_map::StructureIndex;

const MAGIC: &[u8; 8] = b"MCSTRPC0";

const PLACEMENT_FIXED_FIELDS: [(&str, &[&str]); 7] = [
    ("minecraft:tedp", &["HPos"]),
    ("minecraft:tejp", &["HPos"]),
    ("minecraft:tesh", &["HPos"]),
    ("minecraft:shipwreck", &["TPY", "height_adjusted"]),
    ("minecraft:orp", &["TPY"]),
    ("minecraft:iglu", &["TPY"]),
    ("minecraft:omb", &["mcrs:rooms", "mcrs:children"]),
];

pub(crate) struct DumpCase {
    pub seed: i64,
    pub dimension: String,
    pub structure: String,
    pub chunk: ColumnPos,
    pub start: Option<(BoundingBox, Vec<Compound>)>,
}

pub(crate) fn read_nbt(r: &mut bytes::Bytes, label: &str) -> Checked<Compound> {
    let len = r.get_u32_le() as usize;
    let bytes = r.copy_to_bytes(len);
    file_compound(&bytes).map_err(|e| Fault::new(format!("{label}: {e}")))
}

pub(crate) fn file_compound(mut bytes: &[u8]) -> Result<Compound, String> {
    let (_, root) = EncodedTag::read_file(&mut bytes, &mut Budget::unlimited())
        .map_err(|error| error.to_string())?;
    match Tag::from_encoded(root).map_err(|error| error.to_string())? {
        Tag::Compound(compound) => Ok(compound),
        other => Err(format!("not a compound: {other:?}")),
    }
}

pub(crate) fn read_box(r: &mut impl Buf) -> BoundingBox {
    let min = IVec3::new(r.get_i32_le(), r.get_i32_le(), r.get_i32_le());
    let max = IVec3::new(r.get_i32_le(), r.get_i32_le(), r.get_i32_le());
    BoundingBox {
        min: min.into(),
        max: max.into(),
    }
}

fn read_start(r: &mut bytes::Bytes, structure: &str) -> Checked<(BoundingBox, Vec<Compound>)> {
    let bounds = read_box(r);
    let count = r.get_u32_le();
    let mut pieces = Vec::new();
    for i in 0..count {
        pieces.push(read_nbt(r, &format!("{structure} piece #{i}"))?);
    }
    Ok((bounds, pieces))
}

fn read_dump() -> Checked<Vec<DumpCase>> {
    let source = fixture("structure_pieces");
    let mut r = bytes::Bytes::from(source.dump(MAGIC));
    let count = r.get_u32_le();
    let mut cases = Vec::new();
    for _ in 0..count {
        let seed = r.get_i64_le();
        let dimension = dump_string(&mut r);
        let structure = dump_string(&mut r);
        let chunk = ColumnPos::new(r.get_i32_le(), r.get_i32_le());
        let start = if r.get_u8() == 1 {
            Some(read_start(&mut r, &structure)?)
        } else {
            None
        };
        cases.push(DumpCase {
            seed,
            dimension,
            structure,
            chunk,
            start,
        });
    }
    assert!(!r.has_remaining(), "trailing bytes in {}", source.name());
    Ok(cases)
}

pub(crate) fn comparable(piece: &Compound) -> Compound {
    let id = piece.get_str("id").unwrap_or_default();
    let dropped = PLACEMENT_FIXED_FIELDS
        .iter()
        .find(|(piece_id, _)| *piece_id == id)
        .map_or(&[][..], |(_, fields)| fields);
    let mut piece = piece.clone();
    piece.retain(|key, _| !dropped.contains(&key));
    canonical(&piece)
}

mod exhaustive {
    use super::*;

    #[test]
    fn structure_pieces_serialise_as_the_reference_writes_them() -> Checked {
        let dump = read_dump()?;
        let frozen = frozen_shared();
        let mut indices: HashMap<(i64, String), StructureIndex> = HashMap::new();
        let mut buffers = StartBuffers::default();
        let mut compared = 0;
        let mut pieces = 0;
        for case in &dump {
            let id = frozen
                .structure_id(&ResourceLocationBuf::read(&case.structure).unwrap())
                .unwrap();
            let label = format!(
                "seed {} {} {} at {:?}",
                case.seed, case.dimension, case.structure, case.chunk
            );
            let index = indices
                .entry((case.seed, case.dimension.clone()))
                .or_insert_with(|| {
                    build_index(
                        &dimension(&case.dimension).expect("a known dimension"),
                        case.seed,
                    )
                    .expect("the structure index")
                });
            let mut reader = index.reader(&mut buffers);
            let ours = reader
                .site(case.chunk, id)
                .filter(|site| site.biome_ok)
                .and_then(|site| reader.start(case.chunk, id, site));
            let Some((bounds, expected)) = &case.start else {
                assert!(
                    ours.is_none(),
                    "{label}: a start the reference does not have"
                );
                continue;
            };
            let Some(start) = ours else {
                panic!("{label}: no start where the reference has one");
            };
            assert_eq!(start.bounds, *bounds, "{label}: start box");
            assert_eq!(start.pieces.len(), expected.len(), "{label}: piece count");
            let context = PieceContext {
                frozen,
                structure: id,
            };
            for (i, (piece, want)) in start.pieces.iter().zip(expected).enumerate() {
                let got = to_nbt_compound(&context.saved(piece).unwrap()).unwrap();
                assert_eq!(
                    comparable(&got),
                    comparable(want),
                    "{label} piece #{i}: NBT"
                );
                pieces += 1;
            }
            compared += 1;
        }
        assert_eq!((compared, pieces), (592, 40906));
        Ok(())
    }
}
